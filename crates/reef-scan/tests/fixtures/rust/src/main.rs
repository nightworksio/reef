use rust_i18n::t;

struct App;

impl App {
    fn title(&self) -> String {
        t!("app.title", name = "Reef").to_string()
    }
}

fn main() {
    let loader = ();
    println!("{}", fl!(loader, "hello-world"));
    println!("{}", rust_i18n::t!("app.qualified"));
    println!("{}", tr!("app.tr"));
}
