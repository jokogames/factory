// The desktop game (Windows, Linux, macOS); on Android the system starts the library itself.
#[cfg(not(target_os = "android"))]
mod update;

fn main() {
    #[cfg(not(target_os = "android"))]
    {
        update::on_launch();
        update::look_in_background();
    }
    factory::run();
}
