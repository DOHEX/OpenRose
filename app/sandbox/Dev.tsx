import { installDevSandbox } from "./controller";
import { SandboxPicker } from "./Picker";
import { mountApp } from "../src/app/bootstrap";

installDevSandbox({ startActive: false });
mountApp({ overlay: () => <SandboxPicker /> });
