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

## Step 2: get the MCP an address the chatbot can reach

There are two paths. Pick the one that matches your chatbot;
they do different things.

### Path A: web chatbots (Gemini, Claude, ChatGPT) — `deploy`

These chatbots run in their company's cloud, so the server must be
reachable from the internet over HTTPS. `deploy` does the whole
thing, through your own Cloudflare account: it creates the tunnel,
sets the DNS record for your domain, generates the bearer token,
and runs the MCP server and the tunnel together.

1. Put your Cloudflare credentials in the shell:

   ```bash
   export CLOUDFLARE_API_TOKEN=<your-token>
   export CLOUDFLARE_ACCOUNT_ID=<your-account-id>
   ```

2. See the plan first, without creating anything:

   ```bash
   forge-anything deploy --domain mcp.example.com --dry-run
   ```

3. Run it for real:

   ```bash
   forge-anything deploy --domain mcp.example.com
   ```

4. It prints the public URL and the bearer token once:

   ```text
   MCP is live at https://mcp.example.com/mcp
   bearer token (printed once, saved in ~/.config/forge-anything/deploy-forge-anything-mcp.json):
   <64 hex characters>
   ```

   Save the token. Anyone with it can call the MCP, and the MCP can
   read and write files and run shell commands, so do not publish
   the URL.

5. Keep this terminal open. The command runs the MCP server and the
   tunnel in the foreground; Ctrl-C stops both, and the chatbot
   loses the connection. Full details, including what the
   Cloudflare token needs and how to rotate the bearer token, are
   in [docs/DEPLOY.md](DEPLOY.md).

### Path B: chatbots on your own machine (Gemini CLI, Claude Code, Codex) — `mcp --http`

`forge-anything mcp --http` on its own is NOT the full thing. It
only serves the MCP on your own machine, at
`http://127.0.0.1:8931/mcp`. No tunnel, no domain, no DNS, nothing
leaves the machine, so a web chatbot cannot reach it. Use it only
when the chatbot runs on the same machine.

1. Make a token (any long random string; this is the credential
   the chatbot will send):

   ```bash
   openssl rand -hex 32
   ```

2. Start the server with that token:

   ```bash
   forge-anything mcp --http --auth-token <token>
   ```

   `--port 8931` is the default, so you can add it or leave it
   out. The server prints `listening on
   http://127.0.0.1:8931/mcp (bearer token required)`.

3. Give the chatbot the URL `http://127.0.0.1:8931/mcp` (step 3
   shows the exact commands).

4. Keep this terminal open. Like `deploy`, the server runs in the
   foreground; Ctrl-C stops it.

If you later want a web chatbot to use the same machine, switch to
path A: `deploy` starts its own MCP server and generates its own
token, so the local server and its token are not reused.

## Step 3: connect the chatbot

Use the URL from step 2 as the MCP server URL: the deployed URL
(`https://mcp.example.com/mcp`) for path A, or
`http://127.0.0.1:8931/mcp` for path B. The steps below are what
each vendor's docs say; the menus change often, so when a step no
longer matches what you see, trust the vendor's page.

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
