mod generated;

fn main() -> brul::ExampleExit {
    brul::Example::new(
        generated::windows(),
        generated::script(),
        generated::names(),
    )
    .run()
}
