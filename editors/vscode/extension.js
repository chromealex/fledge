// Fledge for VS Code: starts `fledge lsp` (spec/editors.md) and talks to it with vscode-languageclient.
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

function start(context) {
  const cmd = vscode.workspace.getConfiguration("fledge").get("path") || "fledge";
  const server = { command: cmd, args: ["lsp"] };
  client = new LanguageClient(
    "fledge",
    "Fledge",
    { run: server, debug: server },
    {
      documentSelector: [
        { scheme: "file", language: "fledge" },
        { scheme: "untitled", language: "fledge" },
      ],
      synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher("**/*.fdg") },
    },
  );
  return client.start().catch((e) => {
    vscode.window.showErrorMessage(
      `Fledge: cannot start \`${cmd} lsp\` (${e.message || e}). Install fledge or set fledge.path.`,
    );
  });
}

function activate(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand("fledge.restartServer", async () => {
      if (client) await client.stop();
      await start(context);
    }),
  );
  return start(context);
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
