import { installDevSandbox } from "./sandbox/dev";
import { SandboxPicker } from "./sandbox/Picker";
import { mountApp } from "./src/bootstrap";

installDevSandbox({ startActive: false });
mountApp({ overlay: () => <SandboxPicker /> });
