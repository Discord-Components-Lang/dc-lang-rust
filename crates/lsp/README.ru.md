<div align="center">
  <p><strong>Русский</strong> · <a href="README.md">English</a></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../.github/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="../../.github/logo-light.svg">
    <img alt="DC Lang" src="../../.github/logo-light.svg" width="420">
  </picture>
  <p>Общий локальный языковой сервер для IntelliJ Platform и VS Code.</p>
</div>

<div align="center">

[![release-v0.3.0](https://img.shields.io/badge/release-v0.3.0-5865f2)](https://github.com/Discord-Components-Lang/dc-lang-rust/releases/tag/v0.3.0) [![Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-286a92)](../../LICENSE)

<a href="#сборка-dcl-lsp">Сборка dcl-lsp</a> · <a href="#контракт-редакторов">Контракт редакторов</a> · <a href="#запросы-расширения">Запросы расширения</a>
</div>

---

## Сборка dcl-lsp

Локальный языковой сервер для файлов .dc в IntelliJ Platform и VS Code. Выполните сборку и тесты из корня Rust-репозитория.

```sh
cargo build --locked --release -p dc-lang-lsp
cargo test --locked -p dc-lang-lsp
```

Запускайте `target/release/dcl-lsp` без аргументов. Сервер использует встроенный компилятор и снимок схемы. Для индексации локальных .dc передайте workspaceFolders или rootUri. После изменений на диске отправьте workspace/didChangeWatchedFiles. Приоритет у открытых буферов. Доступа к сети нет.

## Контракт редакторов

1. Запустите дочерний процесс с раздельными stdin, stdout и stderr. Перед каждым сообщением JSON-RPC 2.0 передавайте `Content-Length: N\r\n\r\n`, затем N байт UTF-8. Лимит входящего тела сообщения составляет 32 МиБ. Журнал идёт в stderr.
2. Отправьте `initialize`, прочитайте `capabilities` и `experimental.dcl` (контракт 1), затем отправьте уведомление `initialized`. Для `*.dc` используйте идентификатор языка `dc`. В VS Code настройте клиент stdio с фильтром документов dc. В IntelliJ свяжите тип файла DC с тем же бинарником и нумеруйте изменения документа IDE. Для каждого открытого URI используйте возрастающие знаковые 32-битные версии.
3. Передайте полный текст в `textDocument/didOpen`. До запроса подсказок или превью отправьте `didChange`. Режим синхронизации 2 принимает последовательные правки диапазонов или полную замену. Строки и позиции UTF-16 отсчитываются от нуля, конец диапазона исключён, CRLF считается одним переносом. Ошибка в правке отклоняет весь пакет. Устаревшие версии игнорируются. При закрытии отправьте `didClose`. После перезапуска заново откройте текущие буферы.
4. В `textDocument/publishDiagnostics` приходит первая ошибка компилятора (DC001–DC004). Успешная компиляция или закрытие очищают диагностику. Отбрасывайте устаревшие версии. Ошибки превью показывайте отдельно.
5. Отправьте запрос `shutdown`, дождитесь null и отправьте уведомление `exit`. При досрочном выходе код завершения равен 1.

Доступны completion, hover, signatureHelp, definition, references, prepareRename, rename, formatting, semanticTokens/full, codeAction, foldingRange и documentSymbol. Легенда подсветки приходит при инициализации. Форматирование выравнивает отступы по insertSpaces и tabSize, сохраняя переносы и многострочные строки. Быстрые исправления опечаток и разделителей предлагаются после успешной пробной компиляции. Индекс работает и с незавершённым вводом. Для переименования файл должен компилироваться до и после правки, а ссылки должны сохранить привязку к объявлениям. Применяйте правки к той же версии. Переходы учитывают импорты. Переименование ограничено файлом. Внешние ключи данных и места вызова шаблона нужно обновлять отдельно.

## Запросы расширения

Всем методам, кроме `dcl/version`, нужен `textDocument: {uri, version?}` открытого буфера. В ответе по документу всегда есть числовая `version`. При выборе шаблона передавайте точное имя `template`. В результате будут `template` и `kind` (message или modal). Поле `args` принимает объект именованных аргументов, массив позиционных или одно скалярное значение. Пропуск поля и null означают отсутствие аргументов.

| Метод | Дополнительные поля | Результат |
| --- | --- | --- |
| `dcl/version` | нет | Строки версий `server`, `spec` и номер `protocol` (1) |
| `dcl/templates` | нет | Список `templates` с полями `name` и `kind` в порядке имён |
| `dcl/parameters` | `template` | `parameters` в порядке объявления с `name`, `type`, `required` без фиксированных заголовков формы. В `structures` по имени структуры доступны упорядоченные поля `name` и `type` |
| `dcl/render` | `template`, необязательное `args` | `payload` от ядра |
| `dcl/preview` | те же | Такой же `payload` для локального отображения в редакторе |
| `dcl/exportJson` | те же | `json` с отступами для сохранения или копирования клиентом |

Пример обмена без заголовков для буфера `message Hello(name: String) { text("Hi $name") }`

```json
{"jsonrpc":"2.0","id":7,"method":"dcl/preview","params":{"textDocument":{"uri":"untitled:hello.dc","version":3},"template":"Hello","args":{"name":"Ada"}}}
```

```json
{"jsonrpc":"2.0","id":7,"result":{"version":3,"template":"Hello","kind":"message","payload":{"flags":32768,"components":[{"type":10,"id":1,"content":"Hi Ada"}]}}}
```

Передавайте текущую версию и отбрасывайте устаревшие ответы, включая ответы для прежних аргументов. Код -32801 означает несовпадение версии. Код -32602 обозначает ошибку параметров, закрытый URI или неизвестный шаблон. При ошибке компиляции -32010 доступны `data.version` и `data.diagnostics`. При ошибке рендеринга -32011 пояснение приходит в `message`. Сервер обрабатывает запросы последовательно. При быстром вводе объединяйте обновления превью на стороне клиента.

[Rust SDK](../../README.ru.md)
