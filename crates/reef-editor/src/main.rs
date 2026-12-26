//! The editor's page, started. Built for a browser it is the page; built for
//! anything else, as the workspace is when it is checked and tested, it is
//! nothing.

#![forbid(unsafe_code)]

#[cfg(target_arch = "wasm32")]
mod page;

fn main() {
    #[cfg(target_arch = "wasm32")]
    page::start();
}

#[cfg(test)]
mod tests {
    #[test]
    fn built_for_no_browser_it_does_nothing() {
        super::main();
    }
}
