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
  export namespace Uri {
    export function file(path: string): Uri;
  }
  export interface TextDocument {
    readonly uri: Uri;
    getText(): string;
  }
  export interface TextEditor {
    readonly document: TextDocument;
  }
  export interface InputBoxOptions {
    prompt?: string;
    placeHolder?: string;
    value?: string;
    password?: boolean;
    ignoreFocusOut?: boolean;
  }
  export interface SaveDialogOptions {
    defaultUri?: Uri;
    filters?: Record<string, string[]>;
    saveLabel?: string;
    title?: string;
  }
  export interface OpenDialogOptions {
    canSelectMany?: boolean;
    filters?: Record<string, string[]>;
    openLabel?: string;
    title?: string;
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
  export interface WorkspaceFolder {
    readonly uri: Uri;
  }
  export namespace workspace {
    export const workspaceFolders: readonly WorkspaceFolder[] | undefined;
    export function getConfiguration(section?: string): WorkspaceConfiguration;
  }
  export namespace commands {
    export function registerCommand(
      command: string,
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      callback: (...args: any[]) => unknown
    ): Disposable;
    export function executeCommand<T = unknown>(command: string, ...rest: unknown[]): Promise<T>;
  }
  export namespace window {
    export const activeTextEditor: TextEditor | undefined;
    export function createOutputChannel(name: string): OutputChannel;
    export function registerCustomEditorProvider(
      viewType: string,
      provider: unknown,
      options?: { webviewOptions?: { retainContextWhenHidden?: boolean } }
    ): Disposable;
    export function showInputBox(options?: InputBoxOptions): Promise<string | undefined>;
    export function showSaveDialog(options?: SaveDialogOptions): Promise<Uri | undefined>;
    export function showOpenDialog(options?: OpenDialogOptions): Promise<Uri[] | undefined>;
    export function showInformationMessage(message: string): Promise<string | undefined>;
    export function showErrorMessage(message: string): Promise<string | undefined>;
  }
}
