import { installDevSandbox } from "./dev";
import { SandboxPicker } from "./Picker";
import { mountApp } from "../src/app/bootstrap";

installDevSandbox({ startActive: true });
mountApp({ overlay: () => <SandboxPicker />, standaloneSandbox: true });
