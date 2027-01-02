# Set up a plugin

Open **Settings → Plugins** and select the plugin name. Its switch controls visibility. A plugin waiting for setup also opens its own settings from the bar or panel. Choose **Sign in** where available. Otherwise follow the numbered steps, paste the value and select **Check**. This reads the real service, even if the plugin is off. Requests may count against your plan. Success shows a sample and saves the settings. After an error you can correct the draft without replacing the saved key. Leaving the page discards unsaved fields.

Pilune stores keys in Windows Credential Manager. A connected browser session takes precedence over a manual key. Sign out to switch back. Check where a key will be sent, especially on self-hosted services. Changing a custom server can require re-entering its key. For an installed CLI, **Use session** runs the official tool only after you choose it. Disconnecting stops Pilune using that session and leaves the tool signed in. No cookies or private CLI files are imported.

## Local plugins in this build

On first launch, Pilune installs six folders in `%APPDATA%\Pilune\plugin`. Existing folders are preserved. Their settings are under **Apps** and **Calendar** in **Settings → Plugins and services**. Use **Open plugins folder** to inspect the files and **Reload** after edits. Removing a folder unloads its provider. Restore it from the matching version of [the plugin directory](../crates/platform/plugin) if needed.

Each folder has a `plugin.toml`. The reserved `command = ["pilune:<folder-name>"]` selects a native calendar provider in this build. The provider runs inside Pilune and requires the matching application build. Regular JSON command and HTTP plugins still use the standard loader.

### CalDAV in the calendar

Open **CalDAV**, enter the account's HTTPS DAV URL, username and app password, and select **Check**. An account URL discovers event calendars on the same host and port. A direct collection URL only shows that calendar. Choose calendars in **Calendars to sync** here or in **Calendar and reminders**. All discovered calendars start selected. Turning one off excludes its events from the calendar and skips its REPORT on refresh.

The read-only sync uses a five-minute interval and the same date window as ICS. It feeds the existing calendar, today view, meeting links and reminders. The bar switch controls the optional seven-day preview. Sync continues with the preview hidden. Remove the stored password to disconnect. Changing the server URL or username requires the app password for that account.

The CalDAV reader adapts GPL-3.0-only code from [fursonek/Smooth](https://github.com/fursonek/smooth).


Each folder has a `plugin.toml`. The reserved `command = ["pilune:<folder-name>"]` selects a native event provider in this build. The provider runs inside Pilune and requires the matching application build. Regular JSON command and HTTP plugins still use the standard loader.

## Download sources for the pill

Steam and Epic Games are on from the start and read only files and windows on this PC. Turn either one off under **Settings → Plugins and services**. They need **Downloads on pill**, which is also on by default, and use the same pill as browser downloads. Expand it to see active downloads. This also works while the launcher runs in the system tray. Each launcher supplies its own progress data, so a percentage may be unavailable.

## Match and chat integrations

Open each plugin under **Apps** to change its settings. All three are off by default.

- **Counter-Strike 2** uses Game State Integration on loopback port 47633. Enable it before launching the game or restart CS2. Pilune creates `game/csgo/cfg/gamestate_integration_pilune.cfg` under the Steam installation of CS2. Disable the switch to remove the unmodified file. Pilune leaves existing user edits and other integrations alone. The taskbar shows CT and T scores, your side, round and bomb status. The pill announces eliminations, an ace, a new round, bomb events and the confirmed final score.
- **League of Legends** reads the local Riot Live Client endpoint during gameplay. Look beside the game icon for team kills, K/D/A and time until respawn. The pill announces kills, assists, a live 3 → 2 → 1 respawn countdown, and a result when the client reports GameEnd. When the game or its League client is in the foreground, the pill hides current League alerts and drops new ones. The taskbar score still updates. A disconnect alone never counts as a loss.
- **RustCord** uses Windows desktop alerts and an unread count in the window title. Allow Windows notifications for RustCord and notification access for Pilune. Messages that produce neither a title count nor a desktop alert may be missing. Discord voice controls remain separate.

Game alerts show the taskbar icon next to a colored event symbol and fall back to the game abbreviation when the icon is unavailable. They use the pill's existing fullscreen feedback and reduced-motion settings. Exclusive fullscreen can hide overlays.

The match integrations and download monitors adapt GPL-3.0-only code from [fursonek/Smooth](https://github.com/fursonek/smooth).

## Bundled connections

The table covers the data this plugin reads. An account login to a dashboard alone does not authorize API calls. “Key” means the documented route for that data requires a key, a registered application, or both. “Browser” uses a system browser with PKCE and a loopback callback. Pilune registers its own client where the issuer supports dynamic registration. The local-session option appears only when the named program is on PATH. These are documentation and public endpoint checks, not a live test with a personal account.

| Plugin | What to enter | Connection and official reference |
|---|---|---|
| Home Assistant | Server URL, long-lived token and up to eight entity IDs | [States and services](https://developers.home-assistant.io/docs/api/rest/). Click a light or switch to toggle it. Use HTTPS when possible. HTTP sends credentials in plain text and only accepts private IPv4 or loopback addresses. Changing the address requires a new token entry. |
| Football | Dedicated key and league code or team number | [Fixtures](https://docs.football-data.org/general/v4/team.html) for the next two weeks. [Free scores can be delayed](https://www.football-data.org/pricing). |
| Formula 1 | Nothing | [Jolpica-F1](https://github.com/jolpica/jolpica-f1/blob/main/docs/README.md) next session and driver standings. Data under [CC BY-NC-SA 4.0](https://github.com/jolpica/jolpica-f1/blob/main/TERMS.md), non-commercial use only. |
| Airing for AniList | Public username | [AniList](https://docs.anilist.co/guide/terms-of-use) airing companion. Reads current shows without storing a list. |
| Chess | Site and public username | [Lichess](https://lichess.org/api) or [Chess.com](https://www.chess.com/news/view/published-data-api). Scores show your side first. Refreshes every 12 hours. |
| Todoist | Personal API token | [Filtered tasks and close](https://developer.todoist.com/api/v1/). A click completes a task and its subtasks or schedules its next occurrence. |
| Toggl Track | Personal API token | [Time entries](https://engineering.toggl.com/docs/api/time_entries) of today and yesterday, every three minutes. Read only. |
| Hacker News | Nothing | [Algolia front page](https://hn.algolia.com/api). Click a story to open it, or its discussion for a text post. |
| Public holidays | Two-letter country code from Windows | [Nager.Date v4](https://nagerholidays.com/api), national public holidays this year and next. [Private or non-profit use](https://nagerholidays.com/legal/termsofservice). |
| Last.fm | Own username and API key | [Personal, non-commercial Pro use only](https://www.last.fm/api/tos). [Today](https://www.last.fm/api/show/user.getRecentTracks) from local midnight and [seven-day artists](https://www.last.fm/api/show/user.getTopArtists). |
| Bluesky | Full handle | [Public profile](https://docs.bsky.app/docs/api/app-bsky-actor-get-profile) and [author feed](https://docs.bsky.app/docs/api/app-bsky-feed-get-author-feed), excluding reposts and replies. |
| Codeforces | Handle | [User and contest methods](https://codeforces.com/apiHelp/methods), with requests spaced over two seconds apart. |
| TV shows | Up to five show names or TVmaze IDs | [TVmaze API](https://www.tvmaze.com/api) next episodes (`embed=nextepisode`). Data under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/); at least 20 calls per 10 seconds, cached 60 minutes, refreshes every hour. |
| On this day | Nothing | [Wikimedia Wikifeeds](https://www.mediawiki.org/wiki/Wikifeeds_API) `onthisday/selected` in Pilune's language when supported (`de`, `en`, `es`, `fr`, `it`, `pt`, `ru`, `tr`, `zh`), otherwise English. Sends a descriptive `User-Agent` per [Wikimedia policy](https://www.mediawiki.org/wiki/Wikimedia_APIs/Access_policy); data under CC BY-SA 4.0, refreshes every 6 hours. Wikimedia schedules Wikifeeds for gradual deprecation. |
| Earthquakes | Minimum magnitude, initially 4.5 | [USGS Earthquake Catalog](https://earthquake.usgs.gov/fdsnws/event/1/) ([GeoJSON format](https://earthquake.usgs.gov/earthquakes/feed/v1.0/geojson.php)), public domain, newest first (up to 8 events), refreshes every 10 minutes. |
| Game deals | Nothing | [CheapShark API](https://apidocs.cheapshark.com/) current deals and store names. Uses CheapShark's required `redirect?dealID=` links and a descriptive `User-Agent`; rate-limited, refreshes every hour. |
| Mastodon | Server domain and public handle | [Account lookup and statuses](https://docs.joinmastodon.org/methods/accounts/), excluding replies and boosts. Some servers restrict unauthenticated API reads. [300 requests per 5 minutes](https://docs.joinmastodon.org/api/rate-limits/); refreshes every 15 minutes. |
| WakaTime | Personal OAuth read token | [Status bar today](https://wakatime.com/developers#status_bar) and [7-day stats](https://wakatime.com/developers#stats) (`read_summaries`, `read_stats`). Standard WakaTime API keys are write-only; get a personal read token at [wakatime.com/oauth](https://wakatime.com/oauth). Under 10 requests/s over 5 minutes; refreshes every 15 minutes. |
| AdGuard Home | Server URL, username and password | [Status and statistics](https://github.com/AdguardTeam/AdGuardHome/blob/master/openapi/openapi.yaml) over HTTP Basic Auth. Read only. Use HTTPS when possible; HTTP sends credentials in plain text and only accepts private IPv4 or loopback addresses. Never follows redirects; changing the address requires re-entering the password. |
| CoinGecko | Coin IDs, currency, initially VND | Public [markets](https://docs.coingecko.com/reference/coins-markets) and [currencies](https://docs.coingecko.com/docs/fiat-currencies-support). |
| crates.io | Crate name, initially serde | Public [crate record](https://crates.io/api/v1/crates/serde). |
| npm | Package name, initially react | Public [registry](https://docs.npmjs.com/using-npm/registry/) and [downloads](https://api.npmjs.org/downloads/range/last-month/react). |
| PyPI | Package name, initially requests | Public [metadata](https://docs.pypi.org/api/json/) and [download statistics](https://pypistats.org/api/). |
| Service status | Nothing | Public [Statuspage data](https://www.githubstatus.com/api), no account. |
| LeetCode | Public profile name or link | [Profile ID](https://support.leetcode.com/hc/en-us/articles/360011884474-How-do-I-change-my-username). The site's public GraphQL query has no documented stability guarantee. |
| DataFast | Website ID when needed, or website key | Browser, [issuer](https://datafa.st/.well-known/oauth-authorization-server), analytics and websites read access. For a [website key](https://datafa.st/docs/api) first pick the site, then Website settings → API. |
| Dub | Sign in or workspace key | Browser, [issuer](https://app.dub.co/.well-known/oauth-authorization-server), analytics.read. [Workspace key permissions](https://dub.co/blog/workspace-api-keys). |
| Linear | Sign in or personal key | Browser, [Linear MCP](https://linear.app/docs/mcp) with read scope. The [personal key](https://linear.app/docs/api-and-webhooks) uses GraphQL. Custom workflow names can differ from the default MCP status labels. |
| Supabase | Project link or reference, plus sign-in or personal token | Browser, [issuer](https://api.supabase.com/.well-known/oauth-authorization-server). Prefer scoped project and analytics reads over a [personal token](https://supabase.com/docs/reference/api/introduction). |
| OpenRouter | Personal sign-in or key | Browser, [OpenRouter PKCE](https://openrouter.ai/docs/guides/overview/auth/oauth) creates a spend-capable key. Pilune suggests $0.01 and 30 days. Revoke it under Keys after local sign-out. [Organization balances](https://openrouter.ai/docs/api/api-reference/credits/get-remaining-credits) may need a [read-only management key](https://openrouter.ai/docs/guides/overview/auth/management-api-keys). |
| Google Analytics | GA4 property, plus existing gcloud ADC or service account JSON | [Analytics quickstart](https://developers.google.com/analytics/devguides/reporting/data/v1/quickstart), analytics.readonly and Viewer on the property. Direct desktop OAuth needs a registered Google client. |
| Search Console | Verified URL or sc-domain identifier, plus existing gcloud ADC or service account JSON | [Authorization](https://developers.google.com/webmaster-tools/v1/how-tos/authorizing), webmasters.readonly and Restricted access to the site. A new OAuth connection needs a registered client. |
| Vercel | Existing CLI session or token, optional team ID | [vercel api](https://vercel.com/docs/cli/api) reads deployments using the signed-in CLI. Otherwise create a short-lived [team token](https://vercel.com/docs/accounts/access-tokens). |
| Sentry | Organization slug and existing CLI session or token, optional host | [sentry api](https://cli.sentry.dev/commands/api/) on sentry.io. For self-hosting use a token with [event:read](https://docs.sentry.io/api/events/list-an-organizations-issues/). Device flow requires a [registered application](https://docs.sentry.io/api/auth/). |
| Polar | Organization token, local time zone | [Access tokens](https://polar.sh/docs/integrate/oat), metrics:read and orders:read. [Client registration](https://polar.sh/docs/api-reference/2026-10/oauth2/create-client) requires a bearer token. |
| Twelve Data (stocks) | Key and one to three tickers | [API key](https://twelvedata.com/docs/introduction/libraries), one ticker initially. |
| DeepSeek | API key | [Balance endpoint](https://api-docs.deepseek.com/api/get-user-balance). The key can spend credits. |
| Dodo Payments | Live key, settlement currency | [Developer → API Keys](https://docs.dodopayments.com/api-reference/introduction), Payments Read only. |
| Gumroad | Personal app access token | [Sales API](https://gumroad.com/api), view_sales. OAuth requires an application. Personal tokens may have broader permissions. |
| Instagram | Professional account token | [Instagram Login](https://developers.facebook.com/docs/instagram-platform/instagram-api-with-instagram-login/), Meta app and instagram_business_basic. |
| Lemon Squeezy | Live API key | [Account API settings](https://docs.lemonsqueezy.com/api/getting-started/requests). Treat it as a write-capable key. |
| Paddle | Live key | [Authentication](https://developer.paddle.com/api-reference/api-keys/), Transactions Read only. |
| Plausible | Stats key, domain and optional server | [Stats API](https://plausible.io/docs/stats-api), select the team first. |
| Resend | Full access key | [Sending access cannot list messages](https://resend.com/docs/dashboard/api-keys/permissions). This key also allows sending. |
| Shopify | Store's myshopify.com domain and Admin API access token | App with read_orders. [Own-store client credentials](https://shopify.dev/docs/apps/build/authentication-authorization/access-tokens/client-credentials-grant) require an installed app and return a short-lived token. An app secret alone will not work. |
| Stripe | Restricted live key | [Create restricted key](https://docs.stripe.com/keys) with [Balance Read](https://docs.stripe.com/stripe-apps/reference/permissions). Connect OAuth requires a registered platform. |
| X | Bearer token and username or link | [Developer app](https://docs.x.com/x-api/introduction) required. Read requests can be billed. |
| YouTube | Restricted API key and channel handle or link | Enable [YouTube Data API v3](https://developers.google.com/youtube/data/guides/authentication) in Google Cloud. Public channel requests use an API key. |

For Google, Pilune asks the installed [gcloud tool](https://docs.cloud.google.com/sdk/gcloud/reference/auth/application-default/print-access-token) for a short-lived token only when selected. A general Google Cloud login may lack the required scopes or quota project. Use the JSON option if the application default credentials (ADC) lack access. For dashboard links that depend on an organization, project or store, select it before following the remaining steps. A sign-in redirect or blocked anonymous request cannot verify the private dashboard screen.

## Built-in online widgets

| Widget | Setup | Source |
|---|---|---|
| Weather | Choose a city once in Calendar and weather. Change it there or on the card. | [Open-Meteo](https://open-meteo.com/en/docs), no key. |
| Air quality | Uses the same city. | [Air quality](https://open-meteo.com/en/docs/air-quality-api), no key. |
| Sunrise and sunset | Uses the same city and local forecast time. | [Forecast](https://open-meteo.com/en/docs), no key. |
| Exchange rates and gold | USD → VND initially. Change the pair and amount on the card. | [Currency API](https://github.com/fawazahmed0/exchange-api), no key. |
| News | A default feed is included. Paste an RSS or Atom feed URL to add a source. | [RSS](https://www.rssboard.org/rss-specification) and [Atom](https://www.rfc-editor.org/rfc/rfc4287), no account. |

Pilune never requests device location for setup. None of these plugins requires a repository. A private project name is not a reliable public package name, so Pilune accepts package links instead of sending local project names to registries.

# Write a plugin

A plugin is a folder with one `plugin.toml` in `%APPDATA%\Pilune\plugin\<name>\`. It can call a web API or run a command that prints JSON. Pilune draws the bar cluster and the card.

This one shows weekly npm downloads:

```toml
name = "npm"
description = "Weekly downloads"
group = "Viết code"       # group in Settings
icon = "k-data-trending"  # built-in icon, or a PNG in the folder
interval = 3600           # seconds between reads, at least 30

[[step]]                  # optional, repeat in display order
text = "Find the package on npm."
link = "https://www.npmjs.com/search?q=react"

[[step]]
text = "Paste the link or package name."

[[field]]                 # a field the user fills in
key = "package"
label = "Package"
placeholder = "react"
help = "Include the @scope if present."
default = "react"

[[request]]               # a request; later ones can use earlier results
name = "week"
url = "https://api.npmjs.org/downloads/range/last-month/{field.package}"

[bar]                     # what the bar shows
pieces = [{ number = "{week.downloads[-7:].downloads|sum|short}" }, { dim = "week" }]

[[card]]                  # blocks in the card, top to bottom
kind = "big_number"
value = "{week.downloads[-7:].downloads|sum|short}"
unit = "downloads this week"

[[card]]
kind = "chart"
points = "week.downloads.downloads"
```

Open Settings → Plugins → **Open plugins folder**, add the folder, press **Reload**, then add the plugin to the bar.

## Main keys

| Key | Meaning |
|---|---|
| `[[step]]` | One short sentence in `text`, optionally a fixed HTTPS `link`. A plugin without steps can set `key_page` and `guide` instead. |
| `[[field]]` | Input field. Use `label` for its name, `placeholder` for a safe example and `help` for where to find it. `secret = true` stores it in Windows Credential Manager. |
| `[[request]]` | HTTP request with `url`, `method`, `headers` and `body`. |
| `command = ["python", "main.py"]` | Run a command instead of `[[request]]`. It prints JSON to stdout within 20 seconds. |
| `[bar] pieces` | Bar pieces: `number`, `text`, `dim`, `line`, `columns`, `ring`, `dots`. |
| `[[card]] kind` | Card block: `big_number`, `rows`, `chart`, `heatmap`, `buttons`, `note`. |

Values use `{path|filter|filter}`. Common filters are `sum`, `count`, `short` (short number), `money:USD`, `percent` and `ago` (relative time).

Except for the bundled Home Assistant private IP option, requests may only use HTTPS or localhost, and only domains written in the file. Secrets never appear on the bar, in cards or in logs.

Bundled plugins are written in Vietnamese and translated by [`plugin-en.tsv`](../crates/core/src/plugin-en.tsv). Your own plugin can use any language.

The [full reference](plugin-reference.md) covers every key and filter. The [54 included plugins](../crates/platform/plugin) are working examples.
