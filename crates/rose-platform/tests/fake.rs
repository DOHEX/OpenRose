//! The fake backend through the `Platform` interface (`docs/architecture.md`
//! 4.3): a real session against a simulated i5, and audio links shared by
//! hosts like the i5 with multipoint off (`docs/hardware-log.md`).

use std::time::Duration;

use rose_platform::{
    ActiveTransport, ControlTransport, DeviceId, Error, FakeHeadphone, FakeWorld, Platform, Trace,
};
use rose_proto::sim::Behavior;
use rose_proto::{Capability, Command, ModelSpec, NoiseMode};
use rose_session::{Mac, Phase, WriteOutcome};
use tokio::time::timeout;

const MAC: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x14, 0x87]);

fn world() -> FakeWorld {
    let world = FakeWorld::new();
    let i5 = &rose_proto::models::by_id("EARFREE_I5")[0];
    world.add(FakeHeadphone::new(i5, MAC));
    world
}

#[tokio::test(start_paused = true)]
async fn a_session_loads_and_confirms_a_write_against_a_simulated_i5() {
    let platform = Platform::fake(&world());
    let found = platform.scan(Duration::from_secs(1)).await.unwrap();
    let advert = found.first().expect("the i5 shows in a scan");
    assert_eq!(advert.device.audio, Some(MAC));
    let model = advert.model.expect("identified");

    let connected = platform.open(&advert.device, model).await.unwrap();
    assert_eq!(connected.transport, ActiveTransport::Gatt);
    let (session, _log) = rose_session::start(model, connected.link, None);
    let mut state = session.state();
    let loaded =
        timeout(Duration::from_secs(30), state.wait_for(|s| s.phase == Phase::Loaded)).await;
    let loaded = loaded.expect("handshake finished").unwrap().clone();
    assert_eq!(loaded.values.noise_mode.map(|r| r.value), Some(NoiseMode::Anc));
    assert!(loaded.values.battery.is_some() && loaded.values.firmware.is_some());

    let outcome = session.send(Command::SetNoiseMode(NoiseMode::Transparency)).await;
    assert_eq!(outcome, Ok(WriteOutcome::Confirmed));

    connected.handle.disconnect().await;
    let closed =
        timeout(Duration::from_secs(5), state.wait_for(|s| s.phase == Phase::Closed)).await;
    assert!(closed.is_ok(), "closing the handle ends the session");
}

#[tokio::test]
async fn one_host_holds_the_audio_link_and_both_hear_of_moves() {
    let world = world();
    let (a, b) = (Platform::fake(&world), Platform::fake(&world));
    let (mut a_changes, mut b_changes) = (a.audio_changes().unwrap(), b.audio_changes().unwrap());

    a.connect_audio(MAC).await.unwrap();
    assert!(a.audio_connected(MAC).await.unwrap());
    assert!(!b.audio_connected(MAC).await.unwrap());
    assert!(b.connect_audio(MAC).await.is_err(), "the i5 refuses a second host");
    assert_eq!(a_changes.recv().await.unwrap().mac, MAC);

    a.disconnect_audio(MAC).await.unwrap();
    b.connect_audio(MAC).await.unwrap();

    assert!(b.audio_connected(MAC).await.unwrap());
    assert_eq!(a_changes.recv().await.unwrap().mac, MAC);
    assert_eq!(b_changes.recv().await.unwrap().mac, MAC);
}

#[tokio::test(start_paused = true)]
async fn auto_falls_back_to_spp_and_explicit_spp_respects_model_support() {
    const HF_MAC: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x14, 0x99]);
    let i5 = &rose_proto::models::by_id("EARFREE_I5")[0];
    let hf = &rose_proto::models::by_id("HEADFREE")[0];
    let world = FakeWorld::new();
    world.add(FakeHeadphone::new(i5, MAC));
    world.add(FakeHeadphone::new(hf, HF_MAC).without_gatt());

    let platform = Platform::fake(&world);
    assert!(platform.capabilities().spp);

    let i5_dev = DeviceId::from_address(MAC.to_string());
    assert!(matches!(
        platform.open_with(&i5_dev, i5, ControlTransport::Spp).await,
        Err(Error::Transport(_))
    ));

    let hf_dev = DeviceId::from_address(HF_MAC.to_string());
    assert!(matches!(
        platform.open_with(&hf_dev, hf, ControlTransport::Gatt).await,
        Err(Error::ServiceNotFound { .. })
    ));

    let connected = platform.open_with(&hf_dev, hf, ControlTransport::Auto).await.unwrap();
    assert_eq!(connected.transport, ActiveTransport::Spp);
    let (session, _log) = rose_session::start(hf, connected.link, None);
    let mut state = session.state();
    let loaded = timeout(Duration::from_secs(30), state.wait_for(|s| s.phase == Phase::Loaded))
        .await
        .is_ok();
    assert!(loaded, "SPP session finished handshake");
    connected.handle.disconnect().await;

    let explicit = platform.open_with(&hf_dev, hf, ControlTransport::Spp).await.unwrap();
    assert_eq!(explicit.transport, ActiveTransport::Spp);
    explicit.handle.disconnect().await;
}

#[tokio::test(start_paused = true)]
async fn auto_opens_spp_first_while_this_host_holds_the_audio_link() {
    const ZIRCON_MAC: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x15, 0x01]);
    const DEAF_MAC: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x15, 0x02]);
    let zircon = &rose_proto::models::by_id("ZIRCON")[0];
    let world = FakeWorld::new();
    world.add(FakeHeadphone::new(zircon, ZIRCON_MAC));
    world.add(FakeHeadphone::new(zircon, DEAF_MAC).without_spp());
    let platform = Platform::fake(&world);
    let device = DeviceId::from_address(ZIRCON_MAC.to_string());

    let mut idle = Trace::default();
    let connected =
        platform.open_traced(&device, zircon, ControlTransport::Auto, &mut idle).await.unwrap();
    assert_eq!(connected.transport, ActiveTransport::Gatt, "no audio link: GATT first");
    assert_eq!(idle.audio_connected, Some(false));
    connected.handle.disconnect().await;

    platform.connect_audio(ZIRCON_MAC).await.unwrap();
    let mut listening = Trace::default();
    let connected = platform
        .open_traced(&device, zircon, ControlTransport::Auto, &mut listening)
        .await
        .unwrap();
    assert_eq!(connected.transport, ActiveTransport::Spp);
    assert_eq!(listening.audio_connected, Some(true));
    let tried: Vec<_> =
        listening.attempts.iter().map(|a| (a.transport, a.failure.is_none())).collect();
    assert_eq!(tried, [(ActiveTransport::Spp, true)]);
    connected.handle.disconnect().await;

    platform.connect_audio(DEAF_MAC).await.unwrap();
    let deaf = DeviceId::from_address(DEAF_MAC.to_string());
    let mut refused = Trace::default();
    let connected =
        platform.open_traced(&deaf, zircon, ControlTransport::Auto, &mut refused).await.unwrap();
    assert_eq!(connected.transport, ActiveTransport::Gatt, "SPP refused: GATT is the fallback");
    let tried: Vec<_> =
        refused.attempts.iter().map(|a| (a.transport, a.failure.is_none())).collect();
    assert_eq!(tried, [(ActiveTransport::Spp, false), (ActiveTransport::Gatt, true)]);
    connected.handle.disconnect().await;
}

#[tokio::test]
async fn auto_reports_both_failures_and_keeps_the_gatt_error_where_spp_is_no_option() {
    const HF_MAC: Mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x14, 0x99]);
    let i5 = &rose_proto::models::by_id("EARFREE_I5")[0];
    let hf = &rose_proto::models::by_id("HEADFREE")[0];
    let world = FakeWorld::new();
    world.add(FakeHeadphone::new(i5, MAC).without_gatt());
    world.add(FakeHeadphone::new(hf, HF_MAC).without_gatt().without_spp());
    let platform = Platform::fake(&world);

    let hf_dev = DeviceId::from_address(HF_MAC.to_string());
    let Err(Error::Fallback { gatt, spp }) =
        platform.open_with(&hf_dev, hf, ControlTransport::Auto).await
    else {
        panic!("both transports failed");
    };
    assert!(matches!(*gatt, Error::ServiceNotFound { .. }), "{gatt}");
    assert!(matches!(*spp, Error::Bluetooth(_)), "{spp}");

    let i5_dev = DeviceId::from_address(MAC.to_string());
    assert!(matches!(
        platform.open_with(&i5_dev, i5, ControlTransport::Auto).await,
        Err(Error::ServiceNotFound { .. })
    ));
}

#[tokio::test(start_paused = true)]
async fn a_model_of_every_family_loads_through_the_fake_backend() {
    let mut picked: Vec<&'static ModelSpec> = Vec::new();
    for model in rose_proto::models::MODELS {
        let family = std::mem::discriminant(&model.family);
        if !picked.iter().any(|m| std::mem::discriminant(&m.family) == family) {
            picked.push(model);
        }
    }
    assert_eq!(picked.len(), 4, "one model per family");
    let world = FakeWorld::new();
    let platform = Platform::fake(&world);
    for (i, &model) in picked.iter().enumerate() {
        let mac = Mac([0xD1, 0x02, 0x03, 0x04, 0x20, i as u8]);
        world.add(FakeHeadphone::new(model, mac));
        let connected = platform.open(&DeviceId::from_address(mac.to_string()), model).await;
        let connected = connected.unwrap_or_else(|e| panic!("{}: {e}", model.id));
        let (session, _log) = rose_session::start(model, connected.link, None);
        let mut state = session.state();
        let loaded = timeout(Duration::from_secs(30), state.wait_for(|s| s.phase == Phase::Loaded))
            .await
            .expect("handshake finished")
            .unwrap()
            .clone();
        assert!(loaded.values.battery.is_some(), "{}: battery", model.id);
        if model.has(Capability::Firmware) {
            assert!(loaded.values.firmware.is_some(), "{}: firmware", model.id);
        }
        connected.handle.disconnect().await;
    }
}

#[tokio::test(start_paused = true)]
async fn writes_end_mismatched_or_unconfirmed_where_the_headphone_ignores_or_keeps_silent() {
    let i5 = &rose_proto::models::by_id("EARFREE_I5")[0];
    let world = FakeWorld::new();
    world.add(
        FakeHeadphone::new(i5, MAC)
            .behaving(Capability::NoiseMode, Behavior::Ignored)
            .behaving(Capability::GameMode, Behavior::Silent),
    );
    let platform = Platform::fake(&world);
    let connected = platform.open(&DeviceId::from_address(MAC.to_string()), i5).await.unwrap();
    let (session, _log) = rose_session::start(i5, connected.link, None);
    let mut state = session.state();
    timeout(Duration::from_secs(30), state.wait_for(|s| s.phase == Phase::Loaded))
        .await
        .expect("handshake finished")
        .unwrap();

    let ignored = session.send(Command::SetNoiseMode(NoiseMode::Transparency)).await;
    assert_eq!(ignored, Ok(WriteOutcome::Mismatch));
    let silent = session.send(Command::SetGameMode(false)).await;
    assert_eq!(silent, Ok(WriteOutcome::Unconfirmed));
    connected.handle.disconnect().await;
}
