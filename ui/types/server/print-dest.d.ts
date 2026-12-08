/**
 * 自動印刷の宛先（printer.autoPrint）の保存時チェック。
 *
 * `autoPdfDir` と違い**エラーにはせず警告に留める**。ディレクトリは「書けるか」を実際に書いて
 * 確かめられるが、プリンターは**実際に印刷して確かめるわけにいかない**（紙が出る）。さらに
 * CUPS が無い環境・確認手段が無い環境もあり、「宛先が無い」のか「確認できない」のかを
 * 区別する必要がある。確実に判定できない以上、保存を止める根拠にはならない。
 *
 * 確認するのは 2 点まで。プリンターの状態（disabled / rejecting）までは追わない。
 *   1. 印刷に使う `lp` があるか
 *   2. `lpstat -p <名前>` で宛先が引けるか
 */
export interface DestCheck {
    /** 警告文（問題なしなら undefined） */
    warn?: string;
}
/**
 * 宛先を確認する。**保存は止めない**——戻り値の warn は UI に出す注意書き。
 * @param name 宛先プリンター名（`lp -d` に渡る値）
 */
export declare function checkPrintDest(name: string, timeoutMs?: number): Promise<DestCheck>;
//# sourceMappingURL=print-dest.d.ts.map