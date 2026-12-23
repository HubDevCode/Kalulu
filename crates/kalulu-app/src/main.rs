use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    kalulu_app::window()?.run()
}
