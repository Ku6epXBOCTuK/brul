# Gallery

Живая галерея стандартных компонентов из `crates/brul-kit/kit/`:

```sh
cargo run -p gallery
```

`T` переключает `dark`/`light`, `Esc` закрывает окно. Галерея — специальный
showcase, не шаблонный пример: `build.rs` явно генерирует `gallery.brul` в
`OUT_DIR` из embedded kit-источников (`brul::build::kit_sources()`) и собирает
его через `brul::build::app`. Новый компонент кита попадает в галерею после
пересборки без ручной правки галереи.
