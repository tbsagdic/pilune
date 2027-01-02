# Plugin reference

A plugin is a folder in `%APPDATA%\Pilune\plugin\<name>\` with a `plugin.toml` file, plus a `.png` icon if you draw your own. New to this? Start with [Write a plugin](plugins.md#write-a-plugin).

- `<name>` is the plugin's ID. If it matches a built-in widget, Pilune skips the plugin and writes a log entry.
- To put the plugin on the bar, turn it on in Settings, or add `<name>` to `[bar] left` or `right` in `%APPDATA%\Pilune\config.toml`.
- A plugin runs while it is on the bar, while its card is open, or when you select **Check**. It stops while the PC is locked.
- **Check** calls the real data source, including commands in external plugins. Only try plugins you trust. A successful check shows the result and saves. After an error your draft stays on the page.

## `plugin.toml`

```toml
name = "npm"
description = "Package downloads"
group = "Viết code"             # group in Settings
icon = "i-node"                 # a PNG in the plugin folder, or a built-in icon ("i-node", "k-globe", ...)
interval = 3600                 # seconds between reads, at least 30 (default 300)
guide = "https://…"             # optional page that explains how to get a key (http/https)

[[step]]                        # setup steps, numbered in this order; `link` is optional, fixed, HTTPS
text = "Open npm and find the package you want to follow."
link = "https://www.npmjs.com/search"

[[step]]
text = "Copy the package name into the field below."

[[field]]                       # a field the user fills in
key = "package"
label = "Package"
placeholder = "react"
help = "The name at the top of the package page."
default = "react"
# secret = true                 # secret: stored in Windows Credential Manager
# optional = true               # may be left empty
# is_host = true                # may be used as the domain in a url, for self-hosted services

[[request]]                     # requests run in order; later ones can use earlier results
name = "week"
url = "https://api.npmjs.org/downloads/range/last-month/{field.package}"
# method = "POST"               # GET by default; also POST, PUT, PATCH, DELETE, HEAD
# headers = { Authorization = "Bearer {field.key}" }
# body = '{"query":"{field.package}"}'
# when = "{field.package}"      # when empty, skip this request without an error
# allow_error = true            # on error, leave the result empty and go on
# items = "data"                # paging, up to 10 pages: the array to join
# has_more = "{page.has_more}"  # there is another page unless this is empty, false or 0
# next = "&starting_after={page.data[-1].id}"  # added to the url; {page_number} counts from 2

[bar]                           # pieces on the bar; the icon is added for you
pieces = [
  { number = "{week.downloads[-7:].downloads|sum|short}" },
  { dim = "week" },
]

[[card]]                        # blocks in the card, top to bottom
kind = "big_number"
value = "{week.downloads[-7:].downloads|sum|short}"
unit = "downloads/week"
note = "{field.package}"
```

Plain fields are saved in `config.toml` under `[plugin.<name>]`. Fields with `secret = true` go to Windows Credential Manager.

## Run a command (`command`)

Instead of `[[request]]`, a plugin can run a command that prints JSON to stdout:

```toml
name = "My command"
command = ["python", "main.py"]
interval = 60
```

- It runs in the plugin folder without a window, for at most 20 seconds and 1 MB of output. After that the whole process tree is stopped.
- Every `[[field]]` field, secrets included, is passed as an environment variable named `PILUNE_<KEY>`: upper case, with other characters replaced by `_`.
- Templates read the result as `{command.…}`.
- If the JSON has `bar` (an array of pieces, or `{ "pieces": [...] }`) or `card` (an array of blocks), Pilune uses it as is. Field names match `plugin.toml`, and `{…}` is not replaced.

## Templates: `{path|filter|…}`

- `{now}` is the current time in Unix seconds and works everywhere. While paging there are also `{page}`, the current response, and `{page_number}`, the next page number, starting at `2`.
- A path follows keys (`a.b`), items (`[0]`, `[-1]`) and slices (`[a:b]`, `[-7:]`, `[:5]`). A key after an array takes that key from every item (`downloads[-7:].downloads`).
- In a `[[card]]` block with `repeat`, write a key of the current item directly (`{name}`) or as `{item.name}`. Other names are still looked up at the root.
- Missing data becomes an empty string.

| Filter | Result |
|---|---|
| `sum` | Sum of an array. |
| `count` | Number of items, keys or characters. |
| `short`, `short:+` | Short number, such as 1.2K. `:+` adds a plus sign to positive numbers. |
| `number`, `number:2`, `number:+` | Number with separators, a fixed number of decimals, or a plus sign. |
| `money:USD`, `money:=path` | Money. `=` reads the currency from the data, as in `money:=charges.data[0].currency`. |
| `cents:USD`, `cents:=path` | Money given in the smallest unit, such as cents. Currencies without decimals (`VND`, `JPY`, `KRW`, `CLP`, …) are not divided. |
| `percent`, `percent:+` | Percent, optionally with a plus sign. |
| `divide:100`, `divide:=path` | Divide. |
| `add:10`, `subtract:10`, `multiply:100` | Add, subtract, multiply. Each also accepts `=path`. |
| `reverse` | Reverse an array. |
| `flatten` | Flatten an array of arrays. |
| `duration` | Seconds as `2:14`. |
| `basic:<password>` | Value of an HTTP Basic `Authorization` header with the value as the name: `Basic {field.key\|basic:api_token}`. |
| `upper` | Upper case. |
| `url` | Percent-encode everything outside RFC 3986 unreserved characters. |
| `ago` | ISO 8601 or Unix time as relative time, such as “5 min ago”. |
| `date`, `date:year` | Date as `25/12` or `25/12/2026`. |
| `days_ago:30` | The time 30 days earlier, in Unix seconds: `{now\|days_ago:30}`. |
| `iso`, `iso:date` | RFC 3339 in UTC, or a local `YYYY-MM-DD` date. |
| `by_day:<time key>:<number key>:<days>` | Group by local day into an array of exactly that many days, today last. Keys can be nested. An empty number key counts items. For an object `{"<Unix seconds>": number}` write `by_day:::365`. |
| `where:<key>=<value>`, `where:<key>!=<value>` | Filter an array. Separate several values with `/`: `where:status=paid/succeeded`. |
| `json` | Parse a JSON string. |
| `map:none=good,minor=warn,*=bad` | Replace a value from a table. `*=` covers the rest, missing data included. |
| `of_max:<path>` | Divide by the largest number in that array, giving 0 to 1. |
| `truncate:40` | Cut text longer than 40 characters and add `…`. |
| `or:text` | Text to use when the value is empty. |
| `sign` | Color name from the sign: `good` above 0, `bad` below 0, `muted` at 0. |

Strings that hold numbers, such as `"345.67"`, count as numbers in filters and charts.

## Several pages

Add `items`, `has_more` and `next` to a request to join up to 10 pages:

```toml
[[request]]
name = "emails"
url = "https://api.stripe.com/v1/charges?created[gte]={now|days_ago:30}&limit=100"
headers = { Authorization = "Bearer {field.key}" }
items = "data"
has_more = "{page.has_more}"
next = "&starting_after={page.data[-1].id}"
```

Later pages keep the first page's domain and redirect rules. Reading stops when `has_more` is empty, `false` or `0`, when the array is empty, or after 10 pages.

## Remember a number each day (`[[remember]]`)

For services that only report the current number, such as followers:

```toml
[[remember]]
name = "followers"
value = "{u.followers_count}"
```

- After each read Pilune saves today's number, up to 90 days, in `%LOCALAPPDATA%\Pilune\plugin-history\<name>.json`.
- Templates read it as `remember.followers`, an array of `{date, value}` with the oldest first. `points = "remember.followers.value"` draws a chart, and `{remember.followers[-1].value|subtract:=remember.followers[0].value|number:+}` shows the change.
- Changing a field, such as the account, clears the history. Secrets and `{google.token}` are not allowed here.

## Google service accounts (`[google]`)

```toml
[[field]]
key = "key_json"
label = "Google service account JSON"
secret = true

[google]
key = "key_json"
scopes = ["https://www.googleapis.com/auth/webmasters.readonly"]
```

- The field must have `secret = true`. The user pastes the JSON or a path to it. Pilune reads the file once and keeps only `client_email` and `private_key`, because Credential Manager allows 2,560 bytes per entry.
- Pilune signs an RS256 JWT with Windows CNG and exchanges it at `https://oauth2.googleapis.com/token` only. The `token_uri` in the file is ignored. The token stays in memory until 5 minutes before it expires.
- Use `{google.token}` in `headers`, `body` or `url` of a request.

## Bar pieces (`[bar] pieces`)

Each piece is an inline table. Add `when = "{…}"` to hide it when the value is empty.

| Piece | Shows |
|---|---|
| `{ number = "…" }` | Number with rolling digits. |
| `{ text = "…", color = "…" }` | Text, optionally colored. |
| `{ dim = "…" }` | Dim text. |
| `{ icon = "i-node" }` | Extra icon. |
| `{ progress = "0.6" }`, `{ ring = "0.75" }` | Progress bar or ring, 0 to 1. |
| `{ line = "path", color = "…" }` | Small line chart. |
| `{ columns = "path" }` | Small columns, starting at 0. |
| `{ dots = ["good", "warn", "bad"] }` | Status dots. |

Colors for `color`: `good`, `warn`, `bad`, `accent` and `muted`. Leave it out for normal text.

## Card blocks (`[[card]]`)

Every block accepts `when = "{…}"` and is hidden when the value is empty.

| `kind` | Keys |
|---|---|
| `big_number` | `value`, `unit`, `note`, and one of `icon`, `ring` (with `ring_text` for its text), `bars` (0 to 4), `arc` (0 to 1). |
| `tiles` | `items = [{ value = "…", label = "…", note = "…" }]`. |
| `heading` | `name`. |
| `rows` | Repeat over an array with `repeat = "path"` and `limit = 6`, or list fixed rows in `items`. Row keys: `title`, `subtitle`, `value`, `color`, `icon`, `line`, `progress` (bar at the end, 0 to 1), `progress_below` (0 to 1), `link` (page to open), `copy` (text to copy), `dim`. |
| `chart` | `points = "path"`, `columns = true` for columns, `labels = ["…", "…"]`. |
| `heatmap` | `days = "path"`, an array of whole numbers per day, today last. |
| `note` | `text`. |
| `buttons` | `items = [{ name = "…", url = "https://…", primary = true }, { name = "…", copy = "…" }]`. At most one `primary = true` per card. |

## Safety rules

- Requests must use `https://` or `http://localhost`.
- The domain in `url` must be written in `plugin.toml`, or come from a field with `is_host = true` that is not a secret.
- Secrets and `{google.token}` are allowed only in `headers`, `body` and `url`, never on the bar, in the card or in `[[remember]]`. Commands receive secrets through environment variables, never through arguments.
- A request that carries a secret does not follow redirects to another domain.
- `link` and button `url` accept only `http://` and `https://`.
- Errors and logs contain the plugin name and a short reason, never keys or full addresses. After an error the last good result stays, and the wait before the next read doubles, up to 1 hour.
