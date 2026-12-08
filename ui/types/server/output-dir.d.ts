/**
 * PDF 自動出力先（printer.autoPdfDir）の保存時検証。
 *
 * 受信時まで失敗が分からないと、設定した場所・時点から離れたところで ENOENT が出て原因を追いにくい。
 * 保存時に「存在する / ディレクトリである / 実際に書ける」を確認し、その場でエラーにする。
 *
 * **ディレクトリは作成しない**（タイポで意図しない場所を掘るのを避ける。作成は利用者に委ねる）。
 * また保存経路（canEditProfiles ゲート下）でのみ呼ぶ。起動時や接続時には検証しない
 * （出力先が一時的に見えないだけで起動不能・既存設定破壊になるのを避ける）。
 */
export type DirCheck = {
    ok: true;
    path: string;
} | {
    ok: false;
    reason: string;
};
/**
 * 出力先を検証する。成功時は解決後の絶対パスを返す（相対パス・タイポを UI で気づけるように）。
 *
 * 書き込み可否は `access(W_OK)` ではなく**実際に書いて消す**ことで確認する。読み取り専用 FS や
 * ACL では access の結果が実態と食い違うことがあり、「保存は通ったのに受信時に失敗」が起きるため。
 */
export declare function checkOutputDir(dir: string): Promise<DirCheck>;
//# sourceMappingURL=output-dir.d.ts.map