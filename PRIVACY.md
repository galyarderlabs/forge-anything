# Privacy

Forge Anything runs locally on your machine. It has no account system, no
telemetry, and no analytics, and it does not send your data anywhere by
itself.

Network requests happen only when you or your agent explicitly use a feature
that needs one, such as web search or fetch, image or video generation
through a provider you configured, a tunnel you started, or a deploy you
authorized. Those requests go to the provider you configured, under that
provider's privacy policy. API keys and tokens you configure stay in your
local config file and are sent only to the provider they belong to.

Session records and memory are stored in your local Forge workdir. Deleting
that workdir deletes them.
