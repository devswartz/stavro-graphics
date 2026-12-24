# Proposal: a Metal surface for macOS and iPad

**Status: not built. It needs a decision on two `unsafe` calls.** The Apple apps draw with Skia on the CPU until then.

## What blocks it

The crates forbid new first-party `unsafe` code without approval. In skia-safe 0.159 every way into Metal is an `unsafe fn`:

- `gpu::mtl::BackendContext::new(device, queue)`
- `gpu::mtl::TextureInfo::new(texture)`
- `gpu::surfaces::wrap_ca_metal_layer` and `wrap_mtk_view`
- `gpu::backend_textures::make_mtl`

`gpu::direct_contexts::make_metal` is safe, but it takes a `BackendContext`. So no Metal context, on screen or off, can be made without at least the first call.

## The smallest version

Two calls, in one new file, `skia/src/metal.rs`, compiled only for macOS and iOS behind a `metal` feature:

| Call | How often | Why it would be sound |
| --- | --- | --- |
| `BackendContext::new(device, queue)` | once per context | Both pointers come from live, typed `Retained` objects that the same function just made. Skia retains them. |
| `TextureInfo::new(texture)` | once per frame | The pointer comes from the live texture of the drawable that the surface holds until it presents. Skia retains it. |

Everything else has a safe API in `objc2-metal` and `objc2-quartz-core` 0.3: the device, the queue, the `CAMetalLayer` and its settings, `nextDrawable`, the command buffer, `presentDrawable` and `commit`. `objc2-metal` 0.3 would be a new dependency.

The rest of the crate would stay `deny(unsafe_code)`, as it is for `desktop_gl.rs`, with the allowance on those two functions only.

```rust
// A sketch. It has not been compiled.
pub struct MetalSurface {
    skia: gpu::DirectContext,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    layer: Retained<CAMetalLayer>,
    // the current drawable and the Skia surface over its texture
}

#[allow(unsafe_code)]
fn backend(
    device: &ProtocolObject<dyn MTLDevice>,
    queue: &ProtocolObject<dyn MTLCommandQueue>,
) -> mtl::BackendContext {
    // SAFETY: both are live Metal objects of the right type; Skia retains them.
    unsafe { mtl::BackendContext::new(ptr(device), ptr(queue)) }
}

#[allow(unsafe_code)]
fn texture_info(texture: &ProtocolObject<dyn MTLTexture>) -> mtl::TextureInfo {
    // SAFETY: a live texture; Skia retains it.
    unsafe { mtl::TextureInfo::new(ptr(texture)) }
}
```

## How the hosts would use it

- **Rust makes the layer and Swift shows it.** The engine creates the device, the queue and the `CAMetalLayer`, and gives Swift the layer's address. Swift takes it with `Unmanaged.fromOpaque` and adds it to its view. No pointer goes from Swift into Rust. The other direction would need a third `unsafe` call, and a safe exported function that trusts a raw address would be unsound.
- `MetalSurface` is one more concrete `Surface` beside `RasterSurface` and `GlSurface`. `View` and `Painter` do not change.
- The CPU path stays, chosen by `--renderer=cpu` on the Mac and a setting on the iPad, and used by itself when there is no Metal device or the context is lost.
- The offscreen caches become GPU textures on the same context, as they are with GL.
- skia-binaries has prebuilt Skia with Metal for the Apple targets, so CI would not build Skia from source.

## What it would need to prove

- The same draw ops, and pixels within the tolerance that GL is held to, against the CPU raster. The macOS runner has a virtual Metal device; whether Skia accepts it is not tested.
- The M10 and M11 budgets, unchanged, on the runner, a Mac and an iPad.
- With no Metal device, and after a lost context, the app goes on with the CPU and the right pixels.

## The alternative

Keep the CPU raster. It meets the macOS budgets on CI ([DEVICE-RESULTS.md](DEVICE-RESULTS.md)). The Mac and iPad rows there will show whether it also does at their real display sizes, and that is a good reason to measure before deciding.
