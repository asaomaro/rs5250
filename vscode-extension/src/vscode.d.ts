// Minimal ambient VS Code API declarations for standalone typechecking without node_modules.
declare module "node:fs" {
  export function renameSync(oldPath: string, newPath: string): void;
}

declare module "vscode" {
  export type Thenable<T> = PromiseLike<T>;
  export enum ExtensionMode {
    Production = 1,
    Development = 2,
    Test = 3,
  }
  export interface Uri {
    readonly fsPath: string;
    toString(skipEncoding?: boolean): string;
  }
  export namespace Uri {
    export function file(path: string): Uri;
    export function parse(value: string, strict?: boolean): Uri;
  }
  export namespace env {
    export function asExternalUri(target: Uri): Thenable<Uri>;
    export function openExternal(target: Uri): Thenable<boolean>;
  }
  export class Position {
    constructor(line: number, character: number);
    readonly line: number;
    readonly character: number;
  }
  export class Range {
    constructor(start: Position, end: Position);
    readonly start: Position;
    readonly end: Position;
  }
  export class WorkspaceEdit {
    replace(uri: Uri, range: Range, newText: string): void;
  }
  export interface TextDocument {
    readonly uri: Uri;
    getText(): string;
    positionAt(offset: number): Position;
    save(): Thenable<boolean>;
  }
  export interface TextDocumentChangeEvent {
    readonly document: TextDocument;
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
    validateInput?: (value: string) => string | undefined | null;
  }
  export interface QuickPickItem {
    label: string;
    description?: string;
    detail?: string;
  }
  export interface QuickPickOptions {
    title?: string;
    placeHolder?: string;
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
    export function applyEdit(edit: WorkspaceEdit): Thenable<boolean>;
    export function onDidChangeTextDocument(
      listener: (e: TextDocumentChangeEvent) => unknown
    ): Disposable;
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
    export function showQuickPick<T extends QuickPickItem>(
      items: readonly T[],
      options?: QuickPickOptions
    ): Promise<T | undefined>;
    export function showQuickPick(
      items: readonly string[],
      options?: QuickPickOptions
    ): Promise<string | undefined>;
    export function showSaveDialog(options?: SaveDialogOptions): Promise<Uri | undefined>;
    export function showOpenDialog(options?: OpenDialogOptions): Promise<Uri[] | undefined>;
    export function showInformationMessage(message: string): Promise<string | undefined>;
    export function showWarningMessage(message: string): Promise<string | undefined>;
    export function showErrorMessage(message: string): Promise<string | undefined>;
  }
}
