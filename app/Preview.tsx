// The app with a scripted session in place of the nshm's, to see every state without a device:
// `nsh run Preview.tsx`. Imports run in order, so the stand-in is installed before the app's store reads `Rose`.
import "./preview/install";
import "./App";
