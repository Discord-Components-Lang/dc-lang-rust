<div align="center">
  <p><strong>Русский</strong> · <a href="README.md">English</a></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/logo-light.svg">
    <img alt="dc-lang" src=".github/logo-light.svg" width="420">
  </picture>
  <p>Меняйте сообщения и формы Discord без пересборки Rust-бота.</p>
</div>

<div align="center">

[![Версия][version]][manifest] [![Rust][rust]][manifest] [![Apache 2.0][license]][license-file]

<a href="#quick-start">Быстрый старт</a> · <a href="#install">Подключение</a> · <a href="docs/api.md">API</a> · <a href="#benchmarks">Замеры</a> · <a href="#модули">Модули</a>
</div>

---

## Зачем нужен dc-lang

Карточке профиля нужны данные пользователя, кнопки и разные варианты разметки для пустого списка ролей. Вынесите разметку в файл `.dc` и передавайте данные из команды бота. Один шаблон можно использовать в нескольких командах и менять во время работы приложения.

## Возможности

- Изменяйте файлы без перезапуска. При ошибке компиляции бот продолжит работать с последней загруженной версией.
- Используйте сообщения Components V2 и модальные окна, включая меню, галереи, селекты и кнопки.
- Передавайте структуры Serde, кортежи, векторы и именованные аргументы через одинаковый синтаксис макросов.
- Описывайте типы, значения по умолчанию, условия, циклы, цвета и упоминания прямо в шаблоне.
- Делите кэш между задачами Tokio или создавайте независимые движки для разных ботов.
- Получайте JSON для своего клиента или отправляйте его через общий адаптер Serenity и Poise.

<a id="quick-start"></a>
## Быстрый старт

Из корня этого репозитория запустите готовый пример. Токен Discord не нужен.

```sh
cargo run --locked --example quickstart
```

[Пример](examples/quickstart.rs) передаёт структуру Rust через Serde в [шаблон PlayerProfile](components/profile.dc#L56). Шаблон выводит имя, уровень и роли игрока. Для тех же данных можно использовать вложенный объект прямо в макросе.

```rust
dcl::init("components").await?;
let data = dcl::render!("profile/PlayerProfile", {
    player: {
        name: "Alice", level: 25, is_premium: true,
        roles: ["Admin", "Moderator"],
    },
}).await?;
```

<a id="install"></a>
## Подключение

Для установки с [crates.io](https://crates.io/crates/dc-lang/0.3.0) выполните `cargo add dc-lang@0.3.0 --rename dcl`. [Библиотека Python](https://github.com/Discord-Components-Lang/dc-lang-python) использует тот же пакет dc-lang-core.

Если каталог библиотеки находится рядом с проектом бота, добавьте в его `Cargo.toml` следующие зависимости. Для сборки нужен Rust с поддержкой edition 2024 и let chains. Проверено на Rust 1.100.1.

```toml
[dependencies]
dcl = { package = "dc-lang", path = "../dc-lang-rust" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

Скопируйте [components/profile.dc](components/profile.dc) в папку `components` бота. Относительные пути отсчитываются от рабочей директории процесса. Для шаблонов рядом с исполняемым файлом есть [BaseDir::Executable](docs/api.md#paths).

Функция Cargo `watch` включена по умолчанию. Для отправки через установленный у вас SDK добавьте `features = ["discord"]` к зависимости `dcl`.

## Использование

Последняя часть пути выбирает объявление. Например, `profile/Inventory` обращается к `message Inventory` в файле `components/profile.dc`.

```rust
let name = "Алиса";
let roles = vec!["Admin", "Moderator"];
let card = dcl::message!("profile/Profile", { name, level: 25, roles }).await?;
let reply = dcl::reply!(123456789, "profile/Profile", [name, 25, roles]).await?;
let empty = dcl::render!("profile/Inventory", [vec![]]).await?;
let modal = dcl::open_modal!("profile/Feedback").await?;
```

`[]` передаёт ноль аргументов. `[[]]` и `[vec![]]` передают один пустой список. Корневые макросы возвращают `serde_json::Value`. Сетевые запросы выполняют макросы в `dcl::discord`.

→ [Ответы на взаимодействия, Poise, Serenity и кэш](docs/api.md) · [Примеры языка](tests/fixtures)

<a id="benchmarks"></a>
## Производительность

Один рендер создаёт полный JSON сообщения или формы. В каждой серии выполнено 1000 последовательных вызовов. В смешанной серии шаблоны чередуются, каждый вызывается 250 раз.

| Шаблон | Содержимое | 1 с кэшем | 1000 с кэшем | 1000 без кэша |
| --- | --- | ---: | ---: | ---: |
| [NotFound](components/profile.dc#L36) | Один текстовый блок | 3,29 мкс | 1,05 мс | 116,96 мс |
| [Feedback](components/profile.dc#L40) | Форма с подписью и полем ввода | 12,81 мкс | 2,71 мс | 120,57 мс |
| [PlayerProfile](components/profile.dc#L56) | Структура Player, условие, две роли и кнопка | 27,69 мкс | 9,13 мс | 130,36 мс |
| [Expedition](components/expedition.dc) | Три задания, вложенные циклы наград, селект, кнопки и меню | 79,25 мкс | 36,03 мс | 173,37 мс |
| Смешанная серия | По 250 вызовов каждого шаблона | — | **14,41 мс** | **144,60 мс** |

Медиана 31 замера в одном потоке Tokio с отключённым наблюдением за файлами. Для замеров с кэшем каждый шаблон предварительно вызывается 100 раз. Для замеров без кэша отдельный движок очищает кэш шаблонов перед каждым вызовом. В сумму входят чтение и компиляция всего файла и построение JSON. Время очистки, кодирование в байты и сетевые запросы исключены. Файловый кэш ОС не сбрасывается.

AMD Ryzen 5 5560U · Linux x86-64 · Rust 1.100.1 · профиль Cargo `bench`.

```sh
cargo bench --bench render
```

[Код измерений и входные данные](benches/render.rs) · [Все шаблоны](components)

## Пакеты и диагностика

Корневой пакет `dc-lang` сохраняет импорт `dcl`, функции и макросы. [dc-lang-runtime](crates/runtime/README.ru.md) отвечает за файлы, кэш и перезагрузку через Tokio. Отключение `watch` оставляет ручную перезагрузку. Для работы только в памяти подключите [dc-lang-core](crates/core/README.ru.md) напрямую без Tokio.

[dc-lang-lsp](crates/lsp/README.ru.md) предоставляет общий сервер для IntelliJ Platform и VS Code. Команда `cargo build --release --locked -p dc-lang-lsp` собирает `target/release/dcl-lsp`. Протокол stdio и примеры запросов превью описаны в руководстве сервера.

```rust
let error = dc_lang_core::compile_detailed("message X { text(missing) }").unwrap_err();
assert_eq!(error.code, "DC003");
assert_eq!(error.start.character, 17);
```

`compile_detailed` возвращает первую ошибку компиляции. Диапазон полуоткрытый, позиции отсчитываются от нуля. Поле `byte` задаёт смещение в UTF-8, `line` и `character` подходят для LSP с UTF-16, `column` считает скалярные значения Unicode. Обычная функция `compile` сохраняет текстовый формат с нумерацией от единицы. Ошибки входных данных и рендеринга остаются текстовыми.

## Разработка

Версия языка `SPEC_VERSION` берётся из [снимка схемы](crates/core/schema.json). Исходная спецификация находится в соседнем репозитории `.github/spec`, общие примеры — в `dc-lang-examples`. Сборка использует локальные файлы. Для автономной работы с пустым кэшем заранее выполните `cargo fetch --locked` с доступом к реестру.

```sh
python3 tools/spec.py
cargo test --workspace --locked --offline --all-features
cargo test --workspace --locked --offline --no-default-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo doc --workspace --all-features --no-deps
```

При наличии соседних репозиториев выполните `python3 tools/spec.py --check`. После согласованного изменения спецификации или примеров выполните `python3 tools/spec.py --sync`, проверьте изменения таблиц, контрольных сумм в `spec.lock` и примеров в `tests/shared`, повторите тесты. Порядок публикации — ядро, runtime, затем фасад.

## Импорт Discord JSON

`cargo run --locked --bin dc-import -- payload.json result.dc` читает UTF-8 и записывает исходник только после проверки. Пропущенный путь или `-` означает stdin или stdout. В Rust используйте `dcl::import_json(raw)?` или `dcl::import_file(path)?`, затем `dcl::compile(&source)?.render("Imported", ())?`. Всё выполняется локально. [Парные примеры](tests/import) соответствуют [экспорту](tests/shared/expected).

| Discord | Исходник |
|---|---|
| components и flags 32768 (по умолчанию) | message Imported |
| title, custom_id, components | modal Imported с явным заголовком |
| type и style | Вызов по схеме, включая стили кнопок и полей. Для действия меню пропущенный style равен 1 |
| components, options, items, groups, component, accessory | Вложенные блоки в порядке массива, аксессуар после текста |
| label, accent_color, media.url или file.url | title, color, url |
| emoji, default_values | Строка эмодзи и типизированные константы списков с исходными строковыми ID |
| size, spacing, channel_types, file_types | Имена перечислений или расширения |

Прочие допустимые параметры сохраняют имена, отсутствующие остаются пропущенными. Числовые id компонентов необязательны, положительны и уникальны при наличии. Рендерер нумерует их заново. custom_id сохраняются. Результат содержит литералы, восстановить циклы, переменные и комментарии нельзя. Лимиты — 1 МиБ, глубина 32, до 512 узлов и обычные ограничения рендера. Повторные ключи, дополнительные поля, другие флаги, обёртки ответов и значения, меняющиеся при рендере (например, текстовые псевдонимы emoji), вызывают ошибку.

В экспорте редактора допустимы пустые content и embeds, tts=false и variables="expr". У кнопки с эмодзи пустая подпись опускается. Каждый action_set_id должен ссылаться на отдельную запись с пустым массивом actions и становится custom_id кнопки или действия меню либо value варианта списка. Непустые действия, отсутствующие ссылки и конфликты вызывают ошибку. Обработчики кнопок реализуются в боте.

У string_select с такими вариантами без custom_id создаётся select_<id> из числового ID списка. Поля отправителя username и avatar_url сохраняются в комментарии к объявлению. При отправке вебхука передавайте их отдельно.


## Повторное использование элементов

```dc
component Greeting(user_name: String) {
    text("Hello, $user_name!")
}
message Welcome(first: String, second: String) {
    Greeting(user_name=first)
    Greeting(user_name=second)
}
```

Передайте `{"first":"Ada","second":"Lin"}` в `Welcome`. Два вызова создают два текста. Компоненты могут вызывать друг друга в пределах файла без рекурсии. Передавайте данные через параметры. В превью и при отправке выбирайте сообщение или форму. Внутри формы вызовы запрещены.

## Модули

```dc
import { BRAND, Player, Greeting } from "./lib/shared.dc"
message Modules(player: Player) { text(BRAND) Greeting(player) }
```

См. [shared.dc](tests/shared/templates/lib/shared.dc). Для каталога используйте `dcl::compile_file(root, "Modules.dc")`, для карты исходников UTF-8 — `compile_project(entry, &files)`, для своего загрузчика — `compile_with`. Пути относительны к текущему файлу. Доступны только собственные константы, структуры и компоненты модуля. Циклы, коллизии, абсолютные пути и выход из корня запрещены. Поле `Diagnostic::cause` сохраняет диапазоны по всей цепочке.

Движок отслеживает весь граф. При отключённом наблюдении `reload("lib/shared")` обновит зависимые программы, а `invalidate` удалит их из кэша. При ошибке перезагрузки сохраняется последняя рабочая версия. Ранее полученный CompiledTemplate сохраняет свой снимок.

## Лицензия

[Apache License 2.0](LICENSE)

[version]: https://img.shields.io/badge/dc--lang-0.3.0-5865f2
[rust]: https://img.shields.io/badge/Rust-2024-374151
[manifest]: Cargo.toml
[license]: https://img.shields.io/badge/license-Apache--2.0-286a92
[license-file]: LICENSE
