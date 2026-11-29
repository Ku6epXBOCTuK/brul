mod generated;

fn main() -> brul::ExampleExit {
    brul::Example::new(
        generated::windows(),
        generated::script(),
        generated::names(),
    )
    .platform(brul::PlatformRunOptions {
        factory: brul::webview::factory(),
        ready: Box::new(|_| {}),
    })
    .run()
}
