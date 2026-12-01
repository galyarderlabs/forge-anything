# Connect a chatbot to the MCP, step by step

Any chatbot that speaks MCP can use Forge Anything: the MCP carries
the tools and the workflow, and the chatbot is just the chat window.
Install it once, put it on the internet, connect the chatbot, approve
it, and ask it to work. The chatbot never installs the skills; it
uses the MCP.

## What you need

- The MCP server URL and its bearer token (step 2 gives you both).
- A chatbot account on a plan that allows custom MCP servers (see
  the notes per chatbot in step 3).

## Step 1: install the CLI

On the machine that will run the MCP server:

```bash
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh
forge-anything --version
```

It prints `Forge Anything v4.3.0` (or newer). Details are in
[docs/MCP.md](MCP.md).

## Step 2: put the MCP on the internet

Web chatbots (Gemini, Claude, ChatGPT) run in their company's cloud,
so the server must be reachable from the internet over HTTPS. One
command does it, through your own Cloudflare account:

```bash
export CLOUDFLARE_API_TOKEN=<your-token>
export CLOUDFLARE_ACCOUNT_ID=<your-account-id>
forge-anything deploy --domain mcp.example.com
```

It prints the public URL and the bearer token once:

```text
MCP is live at https://mcp.example.com/mcp
bearer token (printed once, saved in ~/.config/forge-anything/deploy-forge-anything-mcp.json):
<64 hex characters>
```

Save the token. Anyone with it can call the MCP, and the MCP can
read and write files and run shell commands, so do not publish the
URL. Full details, including what the Cloudflare token needs and how
to rotate the bearer token, are in [docs/DEPLOY.md](DEPLOY.md).

If the chatbot runs on your own machine (Gemini CLI, Claude Code,
Codex), you can skip the tunnel and serve it locally instead:

```bash
forge-anything mcp --http --port 8931 --auth-token <token>
```

## Step 3: connect the chatbot

Use the URL from step 2 (`https://mcp.example.com/mcp`) as the MCP
server URL. The steps below are what each vendor's docs say; the
menus change often, so when a step no longer matches what you see,
trust the vendor's page.

### Gemini app (gemini.google.com)

Custom apps only work with a personal Google account (not work or
school), for adults in the US, in English, with History on. Connect
them on the web; once connected they also work in the mobile app.

1. On gemini.google.com, open **Settings**, then **Connected Apps**.
2. Under **Custom apps**, select **Add a custom app** and enter the
   MCP server URL.
3. If it asks for a client ID and secret, leave them blank: Forge
   registers Gemini automatically (dynamic client registration).
4. Select **Next**. Gemini opens the authorize page: approve it
   (step 4).
5. In a chat, type `@` and select the custom app to use it.

### Claude (claude.ai)

The server must be reachable over the public internet over HTTPS.
On the Free plan you can add one custom connector.

1. Open **Customize**, then **Connectors**, and click **Add custom
   connector**. (On a Team or Enterprise plan, an Owner adds it in
   **Organization settings**, then **Connectors**.)
2. Enter a name and the MCP server URL, then **Continue**.
3. Under **Authentication**, choose **Sign in now**.
4. Under **OAuth client**, choose **Register automatically** (dynamic
   client registration).
5. Click **Add**, then **Connect**. Claude opens the authorize page:
   approve it (step 4).
6. In a chat, click **+**, then **Connectors**, and turn the
   connector on for that conversation.

### ChatGPT (chatgpt.com)

Custom connectors need Developer mode, on a Plus, Pro, Business,
Enterprise, or Education plan. On a Business or Enterprise workspace,
an admin may need to allow them first.

1. Open **Settings**, then **Connectors**, then **Advanced**, and
   turn on **Developer mode**. (On some accounts the switch is under
   **Settings**, then **Security and login**.)
2. Back in **Settings**, then **Connectors**, click **Create**.
3. Enter a name and the MCP server URL, set **Authentication** to
   **OAuth**, tick the box that says you trust the connector, and
   click **Create**.
4. ChatGPT opens the authorize page: approve it (step 4).
5. In a chat, type `@` and select the connector to use it.

### Terminal chatbots (Gemini CLI, Claude Code, Codex)

These run on your machine, so they can use the local server from
step 2, or the deployed URL. They take the bearer token as a header:

```bash
# Gemini CLI
gemini mcp add --transport http forge https://mcp.example.com/mcp \
  --header "Authorization: Bearer <your-token>"

# Claude Code (first use opens the OAuth sign-in in your browser;
# --header skips it and uses the token directly)
claude mcp add --transport http forge https://mcp.example.com/mcp \
  --header "Authorization: Bearer <your-token>"

# Codex
codex mcp add forge --url https://mcp.example.com/mcp
codex mcp login forge
```

## Step 4: approve the connection

Whichever chatbot you connected, it opens the Forge authorize page
in your browser. The page asks for a secret: paste the bearer token
from step 2 (or `FORGE_OAUTH_SECRET` when you set one). Only the
operator, who holds the token, can approve a client. After approval
the chatbot goes back to the chat with the MCP connected.

The authorize screen is the only gate: the OAuth layer is for
client compatibility, not multi-user auth. The bearer token is still
the credential.

## Step 5: check it works

Ask the chatbot, in a fresh chat:

> what Forge skills do you have?

A connected chatbot answers by calling `list_skills` and names the
skills (for example `using-forge-anything`). If it says it has none,
or that it cannot reach any tools, the connection did not finish:
see below.

Then ask it to do real work, for example:

> read the skill `using-forge-anything` and tell me how a Forge
> project starts.

## If it does not connect

- **"Account linking is required" (Gemini).** Gemini sometimes
  fails the first connect even when the server is fine, then the
  identical retry works. Try the same steps once more before
  changing anything.
- **The authorize page asks for a secret.** It wants the bearer
  token from step 2, not your chatbot password.
- **401 Unauthorized.** The token is missing or wrong. Check the
  bearer token the client sends (or the secret you pasted on the
  authorize page) against the one `deploy` printed.
- **Gemini will not let you add a custom app.** Check the
  requirements at the top of the Gemini section: personal account,
  US, 18 or over, History on, English. Work and school accounts
  cannot add them.
- **Claude will not let you add a connector.** On the Free plan
  there is a limit of one custom connector; on Team and Enterprise
  only an Owner can add one.
- **ChatGPT has no Create button.** Developer mode is off, or your
  workspace admin has not allowed custom connectors.
- **The menus do not match these steps.** The vendors rename them
  often. The URL and the OAuth flow stay the same; follow the
  vendor's current page for the clicks.
