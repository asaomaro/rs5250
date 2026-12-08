/** ZIP に入れる 1 件 */
export interface ZipEntry {
    /** アーカイブ内のパス。`/` 区切り。先頭に `/` を付けない */
    path: string;
    data: Uint8Array;
    /** 更新日時。省略時は MS-DOS 形式の最小値（1980-01-01） */
    modifiedAt?: Date;
}
export declare function crc32(data: Uint8Array): number;
/** ZIP のバイト列を組み立てる */
export declare function buildZip(entries: readonly ZipEntry[]): Uint8Array;
//# sourceMappingURL=zip-writer.d.ts.map