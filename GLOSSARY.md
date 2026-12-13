# OpenRose

The language for controlling ROSE / ROSESELSA headphones: what a model offers, what the user can change, and what the device says back.

## Language

**Model**:
A headphone configuration RoseLink registers under one device type name, such as `EARFREE_I5`.
_Avoid_: device type, product, configuration

**Branch**:
A part of a **Model** that RoseLink tells apart by advertised prefix because its options differ, such as OpenFeel's three prefixes. Most **Models** have none.
_Avoid_: sub-model, prefix variant

**Family**:
The wire protocol a **Model** speaks: F8, ZT, RS Common or RS Common V2.
_Avoid_: protocol, dialect

**Capability**:
A user-facing control that a **Model**'s RoseLink configuration exposes, such as spatial audio or tap control. Having it means the configuration builds the control. It does not prove that the firmware accepts writes to it.
_Avoid_: feature, function

**Setting**:
One value the user can write and the device reports back. It belongs to exactly one **Capability**, and a **Capability** may group several of them, such as spatial audio's switch, head tracking and content.
_Avoid_: option, field, property

**Reported value**:
The last value the device reported for a **Setting**, or for read-only state such as battery or firmware. A write never sets it.
_Avoid_: current value, state

**Write outcome**:
How a write to a **Setting** ended, judged by the **Reported value** that follows: confirmed, mismatch or unconfirmed. A command that writes no **Setting**, such as finding the device, ends written.
_Avoid_: write result, write status

**Connection**:
This host's hold on one headphone, from starting to connect until it is idle again; it is connecting, connected, lost or failed. A newer **Connection** replaces an older one, and each carries at most one **Session**.
_Avoid_: link, attachment

**Session**:
The control exchange of one **Connection**, from the handshake to the disconnect. It decides each write's **Write outcome**.
_Avoid_: link
