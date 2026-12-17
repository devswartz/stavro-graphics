//! The smoke run (filled in after the skeleton).
use crate::window::Built;

pub async fn run(_app: &gtk::Application, _b: Built, _dir: &str) -> bool {
    gtk::glib::timeout_future(std::time::Duration::from_secs(2)).await;
    true
}
