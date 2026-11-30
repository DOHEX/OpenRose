import { createPreviewRose } from "./fake-rose";

(globalThis as { __openrosePreview?: unknown }).__openrosePreview = createPreviewRose();
