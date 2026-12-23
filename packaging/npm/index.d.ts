/** Options for {@link mount}. */
export interface MountOptions {
  /**
   * Where the files of this package's `dist` folder are served from. The
   * default is `dist/` beside this module, which is right when the package is
   * served as it is. A bundler moves the module, so copy `dist` to your
   * public folder and name that folder here.
   */
  baseUrl?: string | URL;
  /**
   * `"cpu"` never uses WebGL. By default (and with `"gl"`) WebGL 2 is used
   * when the browser has it, and the CPU otherwise. `?renderer=` in the
   * page's address wins over this.
   */
  renderer?: "gl" | "cpu";
  /** Show the toolbar over the drawing area. Default `true`. */
  toolbar?: boolean;
}

/** A frame read back as straight RGBA, row by row from the top. */
export interface Capture {
  width: number;
  height: number;
  data: Uint8Array;
}

/** What the running drawing areas offer. Area 0 is the mounted one. */
export interface StavroApi {
  /** Draw a whole frame and read it back. */
  requestCapture(area?: number): Promise<Capture>;
  /** Add a drawing area below the first one. Returns its id. */
  createArea(): number;
  /** Dispose of an added area. Area 0 stays. */
  closeArea(area: number): void;
  areaIds(): number[];
}

export interface Mounted {
  /** The element that was appended to the container. */
  element: HTMLElement;
  api: StavroApi;
}

/**
 * Show the drawing area in `container`, which needs a height of its own.
 * Resolves after the engine has started and rejects if it cannot start.
 *
 * One mount per page: the engine is one WebAssembly instance whose glue uses
 * fixed element ids and `window.stavro`. A second call rejects. If Skia
 * cannot use the WebGL context, the page reloads once with `?renderer=cpu`.
 */
export function mount(container: Element, options?: MountOptions): Promise<Mounted>;
