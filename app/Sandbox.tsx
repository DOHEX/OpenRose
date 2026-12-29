import { installDevSandbox } from "./sandbox/dev";
import { SandboxPicker } from "./sandbox/Picker";
import { mountApp } from "./src/bootstrap";

installDevSandbox({ startActive: true });
mountApp({ overlay: () => <SandboxPicker />, standaloneSandbox: true });
