// Minimal ambient VS Code API declarations for standalone typechecking without node_modules.
declare module "vscode" {
  export enum ExtensionMode {
    Production = 1,
    Development = 2,
    Test = 3,
  }
  export interface Uri {
    readonly fsPath: string;
  }
  export interface Disposable {
    dispose(): void;
  }
  export interface SecretStorage {
    get(key: string): Promise<string | undefined>;
    store(key: string, value: string): Promise<void>;
  }
  export interface ExtensionContext {
    readonly extensionMode: ExtensionMode;
    readonly extensionUri: Uri;
    readonly globalStorageUri: Uri;
    readonly secrets: SecretStorage;
    readonly subscriptions: Disposable[];
  }
  export interface OutputChannel extends Disposable {
    append(value: string): void;
    appendLine(value: string): void;
  }
  export interface WorkspaceConfiguration {
    get<T>(section: string): T | undefined;
  }
  export namespace workspace {
    export function getConfiguration(section?: string): WorkspaceConfiguration;
  }
  export namespace window {
    export function createOutputChannel(name: string): OutputChannel;
    export function registerCustomEditorProvider(
      viewType: string,
      provider: unknown,
      options?: { webviewOptions?: { retainContextWhenHidden?: boolean } }
    ): Disposable;
  }
}
