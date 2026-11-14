// 比較用の薄い起動口。端末・API・設定の実装は既存mainへ委譲する
// stdinは寿命だけを表す: 親が異常終了してもEOFでNodeを止める（design 親死活監視）
import { pathToFileURL } from "node:url";

const [entry, ...args] = process.argv.slice(2);
if (!entry) {
  process.stderr.write("サーバーの起動ファイルが指定されていません\n");
  process.exit(2);
}

/** Node本体のSIGTERM処理へ渡す。import中なら既定の終了処理で停止する */
function parentGone() {
  process.kill(process.pid, "SIGTERM");
}
process.stdin.once("end", parentGone);
process.stdin.once("error", parentGone);
process.stdin.resume();

try {
  const { main } = await import(pathToFileURL(entry).href);
  if (typeof main !== "function") throw new Error("invalid main");
  await main(args);
} catch {
  // 例外本文には移行元や環境の値が含まれ得るので、そのまま公開しない
  process.stderr.write("サーバーを起動できませんでした\n");
  process.exit(1);
}
