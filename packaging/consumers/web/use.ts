// Type-checked against the package's index.d.ts, never run.
import { mount, type Capture, type Mounted } from "stavro-graphics-web";

export async function show(element: HTMLElement): Promise<Capture> {
  const { api }: Mounted = await mount(element, { renderer: "cpu", baseUrl: "/stavro/" });
  return api.requestCapture();
}
