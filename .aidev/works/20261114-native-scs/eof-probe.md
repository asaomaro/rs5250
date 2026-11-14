# 合成EOF境界の追加観測（T3）

全EOF1132件を実ACS PrintSCS5250JPS::processSCSへ渡し、remainingLengthとm_spccBehaviorを読む。SCS EOFの受理境界を、Rust実装の条件から推測せず確定するための自作probe。ACSコード/コメントの転記は含まない。プロセスは別に2回起動し、全件同一だった。

- CCSID939、KEY_JAPAN_ENGLISH_EX、jpsUse=true。通信/print serviceを開始しない
- 1126件は通常停止、6件はArrayIndexOutOfBoundsException。内訳はFDの長さ0/1でsubなし4件、SFSS長さ2で横peekなし/長さ3で縦peekなし各1件
- 例外の6件も既処理C1以降の命令が未処理である。RustはD6/D7に従って安全に処理済み本文を返し、ACSの境界外参照を再現しない
- remainingLengthから得た確定prefixは全1132件とも原版でAだけの1ページとなり、装飾なし。完了しているSPCCの影響も次jobのsentinelで観測し、実ACSの値と一致した。1131件が1、1件だけ0
- fixtureの原版値を消さず、contracts/scs/eof-corrections.jsonへ入力・ACS境界・2種類の全page期待値・次job sentinelを別保存。rootのNode採取を再実行して全byte一致。通常Rust試験では保存値だけを読む
- 原典はPrintSCS5250JPS::processSCSのcheckLength→process、FD処理の長さ確認とprocessSetFontSizeScalingの横/縦参照を直接読んだ。新しいクラス/アルゴリズムの表現は移植していない

## 自作Java（合成入力だけを渡す）

```java
import java.util.*;
import java.io.*;
import java.lang.reflect.*;
import com.ibm.eNetwork.ECL.*;
import com.ibm.eNetwork.ECL.print.*;
import com.ibm.eNetwork.ECL.tn5250p.*;
import com.ibm.eNetwork.HOD.acs.jps.*;
/** Synthetic-only parser-boundary probe; no communication is started. */
public class ScsEofBatch {
 public static void main(String[]args)throws Exception {
  Properties p=new Properties();
  p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");
  p.setProperty(ECLSession.SESSION_TYPE,"6");
  p.setProperty(ECLSession.SESSION_CODE_PAGE,"939");
  p.setProperty("codePageKey","KEY_JAPAN_ENGLISH_EX");
  p.setProperty("printDestination","false");p.setProperty("jpsUse","true");
  ScsProbe.LocalPrinter printer=new ScsProbe.LocalPrinter(p);
  Class<?> pages=Class.forName("com.ibm.eNetwork.ECL.tn5250p.PrintSCS5250JPS$JPSPageList");
  Constructor<?> ctor=pages.getDeclaredConstructors()[0];ctor.setAccessible(true);
  Method run=PrintSCS5250JPS.class.getDeclaredMethod("processSCS");run.setAccessible(true);
  BufferedReader input=new BufferedReader(new InputStreamReader(System.in,java.nio.charset.StandardCharsets.US_ASCII));
  String line;
  while((line=input.readLine())!=null) {
   String[] pair=line.split("\t",-1);byte[] data=HexFormat.of().parseHex(pair[1]);
   PrintSCS5250JPS decoder=new PrintSCS5250JPS(null,printer,null,null);
   ScsProbe.set(decoder,"m_commands",new ArrayList<JPSCommand>());
   ScsProbe.set(decoder,"m_states",new Vector<JPSState>());
   ScsProbe.set(decoder,"m_altChars",new Vector<int[]>());
   ScsProbe.set(decoder,"m_pages",ctor.newInstance());
   ScsProbe.set(decoder,"scsBuffer",data);ScsProbe.set(decoder,"currentIndex",0);ScsProbe.set(decoder,"remainingLength",data.length);
   String outcome="ok";
   try {run.invoke(decoder);}catch(InvocationTargetException e){outcome=e.getCause().getClass().getSimpleName();}
   System.out.println(pair[0]+"\t"+outcome+"\t"+ScsProbe.get(decoder,"remainingLength")+"\t"+ScsProbe.get(decoder,"m_spccBehavior"));
  }
  System.exit(0);
 }
}
```
