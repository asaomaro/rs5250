/** 選んだフォント。`face` は `.ttc` から選んだ postscript 名（単一フォントなら未指定） */
export interface MonoFont {
    path: string;
    face?: string;
}
/**
 * 探す候補（ファイルのパス）。**先に来たものを優先**する。
 *
 * - Windows: `MS ゴシック` は日本語 Windows に必ずある古株。`BIZ-UDGothic` は
 *   Windows 10 1809 以降。どちらも等幅であることを利用者の環境で実測した。
 *   フォントの置き場は `%WINDIR%` から引く（`C:\Windows` 決め打ちにしない）。
 *   ユーザーが「自分だけにインストール」したフォントは `%LOCALAPPDATA%` 側に入る。
 * - Linux: 従来どおり Noto CJK。Debian/Ubuntu の既定の置き場。
 * - macOS: **確かめられていないので候補を置かない**（Courier に落ちる。従来と同じ）。
 *   実機で等幅 CJK を確認できたら足す。
 */
export declare function candidateFontPaths(env?: NodeJS.ProcessEnv): string[];
/**
 * 1 つのファイルから等幅 CJK の面を選ぶ。見つからなければ `undefined`。
 *
 * **開けないファイルで落ちない**——探索中に壊れたフォントを踏んでも、
 * 次の候補へ進めるようにする。
 */
export declare function pickMonoFace(path: string): MonoFont | undefined;
/**
 * システムから等幅 CJK フォントを 1 つ選ぶ。無ければ `undefined`（呼び出し側は Courier へ）。
 *
 * 候補を**存在するものだけ**開くので、無い環境でも無駄な例外を出さない。
 */
export declare function findMonoCjkFont(env?: NodeJS.ProcessEnv): MonoFont | undefined;
//# sourceMappingURL=pdf-font.d.ts.map