//! Synchronous imports in the optional browser module. Pointers are valid only
//! for the duration of the call. JS copies bytes before returning to Rust.
use stavro_drawing::Batch;
#[link(wasm_import_module = "compositor")]
extern "C" {
    fn open(name: *mut u8) -> i32;
    fn close();
    fn begin(w: usize, h: usize, rgba: *const u8, clip: *const f32) -> i32;
    fn triangles(
        w: usize,
        h: usize,
        rgba: *const u8,
        vertices: *const [f32; 6],
        count: usize,
    ) -> i32;
    fn finish(output: *mut u8) -> i32;
}
pub struct Device;
impl Drop for Device {
    fn drop(&mut self) {
        unsafe { close() }
    }
}
impl Device {
    pub fn open(mode: u32) -> Option<(Self, String, i32)> {
        if mode == 3 {
            return None;
        }
        let mut name = [0u8; 160];
        let kind = unsafe { open(name.as_mut_ptr()) };
        if kind <= 0 {
            return None;
        }
        Some((
            Self,
            String::from_utf8_lossy(&name)
                .trim_end_matches('\0')
                .to_owned(),
            kind,
        ))
    }
    pub fn draw(
        &mut self,
        (w, h): (usize, usize),
        pixels: &[u8],
        clip: [f32; 4],
        jobs: &[Batch],
    ) -> Option<Vec<u8>> {
        let mut out = vec![0; pixels.len()];
        unsafe {
            if begin(w, h, pixels.as_ptr(), clip.as_ptr()) != 1 {
                return None;
            }
            for job in jobs {
                let (tw, th) = job.texture.size();
                if triangles(
                    tw,
                    th,
                    job.texture.pixels().as_ptr(),
                    job.vertices.as_ptr(),
                    job.vertices.len(),
                ) != 1
                {
                    return None;
                }
            }
            if finish(out.as_mut_ptr()) != 1 {
                return None;
            }
        }
        Some(out)
    }
}
