import { installDevSandbox } from "./dev";
import { SandboxPicker } from "./Picker";
import { mountApp } from "../src/app/bootstrap";

installDevSandbox({ startActive: false });
mountApp({ overlay: () => <SandboxPicker /> });
