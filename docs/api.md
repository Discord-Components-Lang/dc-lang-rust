# API dc-lang

<a id="paths"></a>
## Пути и жизненный цикл

Вызывайте `dcl::init("components").await?` один раз внутри рабочего runtime Tokio. Вызов устанавливает глобальный движок. Для собственной конфигурации используйте вместо него `dcl::builder().directory("components").init().await?`.

Для нескольких каталогов создайте независимые экземпляры. Клоны одного `Engine` разделяют кэш.

```rust
let engine = dcl::builder()
    .directory("components")
    .relative_to(dcl::BaseDir::Executable)
    .watch(true)
    .interval(std::time::Duration::from_millis(250))
    .preload(true)
    .build().await?;
let data = engine.render("profile/Profile", ("Алиса", 25)).await?;
let template = engine.template("profile/Profile").await?;
let data = template.render(("Боб", 11))?;
```

`components` и `./components` эквивалентны. В Unix `/components` означает каталог в корне файловой системы. Доступны базы `WorkingDirectory`, `Executable`, `Custom(PathBuf)`. Ключ `forms/feedback/Feedback` загружает `forms/feedback.dc` и выбирает объявление `Feedback`. Абсолютные пути и переходы `..` в ключе запрещены. Используйте доверенный каталог.

## Аргументы

После инициализации следующие вызовы дают одинаковую карточку из [примера](../components/profile.dc).

```rust
let name = "Алиса";
let roles = vec!["Admin", "Moderator"];
dcl::render!("profile/Profile", { name, level: 25, roles }).await?;
dcl::render!("profile/Profile", [name, 25, ["Admin", "Moderator"]]).await?;
dcl::render!("profile/Profile", [name, 25, vec!["Admin", "Moderator"]]).await?;
dcl::render!("profile/Profile", (name, 25, &roles)).await?;
dcl::render!("profile/Profile", name, 25, &roles).await?;
dcl::render("profile/Profile", (name, 25, &roles)).await?;
```

Один аргумент типа `impl serde::Serialize` разбирается по форме результата. Объект задаёт имена полей, массив передаёт позиционные значения, скаляр задаёт первое значение, `()` пропускает все параметры. Для структуры достаточно `dcl::render!("profile/Profile", my_struct).await?`. Для одного списка используйте `[roles]`, `[vec![]]` или `{ items: roles }`. Неизвестные и повторные аргументы считаются ошибкой.

Пример вложенных данных для [Player.dc](../tests/fixtures/Player.dc) при размещении файла в каталоге шаблонов.

```rust
let data = dcl::render!("Player/Rewards", {
    player: {
        name: "Алиса",
        is_premium: true,
        rewards: [{ name: "Монеты", amount: 100 }],
    },
    show: true,
}).await?;
```

## Форматы Discord

У каждого макроса есть функция с тем же именем. Для функций передавайте `()` при отсутствии параметров.

| Макрос | Результат |
| --- | --- |
| `render!` | Сообщение или данные формы |
| `message!`, `followup!` | Сообщение с флагом Components V2 |
| `reply!(message_id, path, ...)` | Сообщение со ссылкой на исходное сообщение, ID типа u64 |
| `ephemeral!` | Данные приватного сообщения взаимодействия |
| `response!`, `ephemeral_response!` | Ответ типа 4 с обычными или приватными данными |
| `update!` | Ответ типа 7 для обновления сообщения |
| `modal!` | Данные формы |
| `open_modal!` | Ответ типа 9 для открытия формы |

При несоответствии шаблона операции возвращается ошибка. Числовые ID назначаются по порядку обхода. Для обработчиков используйте стабильный `custom_id`. За управление упоминаниями, доступом, вложениями и обработку пользовательских действий отвечает приложение.

## Адаптер discord

Включите `features = ["discord"]`. Макросы используют клиент проекта, возвращают `dcl::Result<()>` и не требуют отдельного токена. Примеры ниже показывают независимые вызовы. Первичный ответ на одно взаимодействие допускается только один раз.

```rust
use dcl::discord as dc;

// Serenity. http — &Http, msg — &Message, cmd — &CommandInteraction.
dc::send!(http, msg.channel_id, "profile/Profile", { name: "Ada" }).await?;
dc::reply!(http, msg, "profile/NotFound").await?;
dc::edit!(http, msg, "profile/Profile", ["Ada", 25]).await?;
dc::respond!(http, cmd, "profile/NotFound").await?;
dc::ephemeral!(http, cmd, "profile/NotFound").await?;
dc::followup!(http, cmd, "profile/NotFound").await?;
dc::edit_response!(http, cmd, "profile/NotFound").await?;
dc::open_modal!(http, cmd, "profile/Feedback").await?;
dc::update!(http, component_interaction, "profile/NotFound").await?;
```

```rust
// Poise. ctx — poise::Context. Зависимость в Cargo должна называться poise.
dcl::discord::send!(ctx => "profile/Profile", { name: "Ada" }).await?;
dcl::discord::reply!(ctx => "profile/NotFound").await?;
dcl::discord::ephemeral!(ctx => "profile/NotFound").await?;
dcl::discord::open_modal!(ctx => "profile/Feedback").await?;
```

Для префиксных команд доступны отправка и ответ на сообщение. Для slash-команд адаптер отслеживает флаг первого ответа Poise. После подтверждения он отправляет follow-up, открывать форму уже поздно. Отвечайте последовательно в рамках одного взаимодействия. Для редактирования и явного follow-up используйте `ctx.http()` и объект взаимодействия. Макросы отправляют JSON без загрузки файлов. Для `attachment://` передайте полученный через корневой макрос JSON и файлы своему клиенту.

Компиляция адаптера проверена с [Poise serenity-next](https://github.com/serenity-rs/poise/tree/233c295d6154f6c6e8e81159a69264a753b3084d) и [Serenity new-components](https://github.com/meditationmind/serenity/tree/7f1e5ee7bc8c8e2495cc2c765663ff8b1aa6e89b). Совместимость с другими версиями зависит от сигнатур HTTP-клиента. Запросы к реальному Discord при тестировании не отправлялись.

## Кэш и обновление

Первый успешный рендеринг публикует дерево всего файла. Аргументы и результат конкретного вызова в кэше не сохраняются. Одновременные запросы к одному файлу разделяют загрузку. Для другого файла доступна независимая загрузка.

Задача Tokio опрашивает содержимое уже загруженных файлов каждые 500 мс по умолчанию. Это фоновое чтение диска. Вызов по прогретому ключу работает в памяти. После двух последовательных пропусков удалённого файла его дерево исключается из кэша. Новые файлы доступны по первому запросу. Отключите опрос через `.watch(false)` или `default-features = false`.

При обновлении движок компилирует весь файл и пробует выполнить объявления, которым хватает значений по умолчанию. Ошибка сохраняет прежнюю версию. Ошибки, зависящие от данных конкретного вызова, выявляются при рендеринге. Полученный через `engine.template(...)` снимок продолжает использовать прежнюю версию даже после обновления.

```rust
let engine = dcl::engine()?;
if let Some(error) = engine.last_error("profile").await? {
    eprintln!("{error}");
}
let stats = engine.cache_stats();
println!("{} files, {} hits", stats.files, stats.hits);
```

Методы `preload`, `reload` и `reload_all` асинхронны. Методы `invalidate`, `clear_cache` и `cache_stats` синхронны. Для всех шести методов есть одноимённые глобальные функции.

## Шаблон внутри бинарного файла

```rust
let program = dcl::compile(include_str!("../components/profile.dc"))?;
let card = program.render("Profile", ("Алиса", 25))?;
```

Здесь файловый наблюдатель и глобальная инициализация не нужны. При изменении встроенной строки программу придётся пересобрать.
