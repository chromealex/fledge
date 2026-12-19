// Fledge for VS Code: starts `fledge lsp` (spec/editors.md) and talks to it with vscode-languageclient;
// debugging runs `fledge dap` (spec/debugging.md).
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

function start(context) {
  const cmd = fledgePath();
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

function fledgePath() {
  return vscode.workspace.getConfiguration("fledge").get("path") || "fledge";
}

// F5 without a launch.json debugs the .fdg file in the editor.
const configs = {
  resolveDebugConfiguration(folder, config) {
    if (!config.type && !config.request && !config.name) {
      const ed = vscode.window.activeTextEditor;
      if (!ed || ed.document.languageId !== "fledge") return config;
      return { type: "fledge", request: "launch", name: "Debug Fledge program", program: ed.document.fileName, cwd: folder ? folder.uri.fsPath : undefined };
    }
    if (!config.program) {
      return vscode.window.showErrorMessage("Fledge: the launch configuration needs a `program`, the main .fdg file").then(() => undefined);
    }
    return config;
  },
};

function activate(context) {
  context.subscriptions.push(
    vscode.debug.registerDebugAdapterDescriptorFactory("fledge", {
      createDebugAdapterDescriptor: () => new vscode.DebugAdapterExecutable(fledgePath(), ["dap"]),
    }),
    vscode.debug.registerDebugConfigurationProvider("fledge", configs),
  );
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
