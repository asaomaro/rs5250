# ACS補助文字の合成検証

出力はacs-evidence.jsonに数値だけを保存した。ACS/JTOpenのコード表現は含めない。以下は今回独立に書いた呼出し用probeであり、IBMの実装ではない。実ホストへ接続しない。

原版ibm1399Dbcsのdecode mapからCP>FFFFのpairとCPを10進数の2列でscratchへ書き、Unicode UCMの別解析でも303件を確認した。元表自体とACSが一致するかを2経路で照合する。`acshod2.jar` の展開とCFR成果物、入力2列、compiled classはリポジトリ外へ置く。

```java
import java.nio.file.*;
import java.util.*;
import com.ibm.eNetwork.HOD.common.*;
public class SupplementaryProbe {
 public static void main(String[] args)throws Exception {
  Properties p=new Properties();p.setProperty("SESSION_CODE_PAGE","1399");p.setProperty("SESSION_TYPE","2");p.setProperty("enableJIS2004","true");
  CodePage c=new CodePage(p,false);int total=0,codePageMatches=0,converterMatches=0;
  for(String row:Files.readAllLines(Path.of(args[0]))){String[] s=row.split(" ");int pair=Integer.parseInt(s[0]),expected=Integer.parseInt(s[1]);byte hi=(byte)(pair>>8),lo=(byte)pair;
   int low=c.db2uni(new byte[]{hi,lo},false)&65535,high=c.db2uni(new byte[]{hi,lo},true)&65535;
   if(Character.isSurrogatePair((char)high,(char)low)&&Character.toCodePoint((char)high,(char)low)==expected)codePageMatches++;
   char[] chars=HODByteToCharConverter.getConverter("Cp1399JIS2004").convertAll(new byte[]{14,hi,lo,15});
   if(chars.length==2&&Character.isSurrogatePair(chars[0],chars[1])&&Character.toCodePoint(chars[0],chars[1])==expected)converterMatches++;
   total++;
  }
  System.out.println("cases="+total+" codepage_matches="+codePageMatches+" converter_matches="+converterMatches);
  if(total!=303||codePageMatches!=total||converterMatches!=total)System.exit(1);
 }
}
```

Java21の `java -m jdk.compiler/com.sun.tools.javac.Main -cp <scratch>/acshod2.jar <scratch>/SupplementaryProbe.java` で自作probeだけをcompileし、`java -Djava.awt.headless=true -cp <scratch>/acshod2.jar:<scratch> SupplementaryProbe <scratch>/supplementary-cases.txt` を実行した。

```text
cases=303 codepage_matches=303 converter_matches=303
```

CodePageはsession type2、1399、enableJIS2004=true。db2uniのboolean false/trueが返す下位/上位を組み合わせ、元表のcode pointを照合する。独立したJIS2004 converterのconvertAllでも完全な対を得た。別のprobeではconvert+flushでもB342/B346の完全な対を確認している。JIS2004無効設定やraw Cp1399を同じ結果とみなさず、ACS実端末全設定/実ホストのparityは未確認として残す。

重複SO/SIなどに対するraw converterのInternalErrorと原版pure decoderの寛容な処理は別観測である。端末parserを飛ばした差だけで本番の回復方式を推定しない。
