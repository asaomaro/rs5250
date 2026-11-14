# ACS装置属性の合成確認

原典CodePageとNVT5250をscratchで開いてから、自作の以下probeで値を照合した。ソースは今回独立に書いた呼出し用で、IBMの実装表現を移植していない。2つのCodePage経路は別instanceであり、後者はECLSession/NVTの実設定処理を通す。host propertyはloopback、StartCommunicationは呼ばない。

```java
import java.util.*;
import com.ibm.eNetwork.HOD.common.CodePage;
import com.ibm.eNetwork.ECL.ECLSession;
import com.ibm.eNetwork.ECL.tn5250.NVT5250;
public class DeviceEnvProbe {
 public static void main(String[] args)throws Exception{
  String[][] cases={{"37","KEY_US"},{"273","KEY_GERMANY"},{"930","KEY_JAPAN_KATAKANA_EX"},{"930","KEY_JAPAN_KATAKANA"},{"939","KEY_JAPAN_ENGLISH_EX"},{"1399","KEY_JAPAN_ENGLISH_EX_EURO"}};
  for(String[] c:cases){
   Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,ECLSession.SESSION_TYPE_5250_STR);p.setProperty(ECLSession.SESSION_CODE_PAGE,c[0]);p.setProperty(ECLSession.SESSION_PS_SIZE,"2");p.setProperty("codePageKey",c[1]);
   CodePage a=new CodePage(p,false);String[] raw=a.getHostCodePage_CharSet();
   ECLSession s=new ECLSession(p);NVT5250 n=new NVT5250("5250",s,s.GetPS(),null);
   System.out.print("cp="+c[0]+" key="+c[1]+" rawCharset="+raw[0]+" rawCP="+raw[1]+" rawKbd="+CodePage.getKbdType(c[1]));
   for(String field:new String[]{"charSet","codePage","kbdType"}){var f=NVT5250.class.getDeclaredField(field);f.setAccessible(true);System.out.print(" nvt_"+field+"="+f.get(n));}System.out.println();
  }
  System.exit(0);
 }
}
```

Java21 compiler moduleでscratchにcompileし、`java -Djava.awt.headless=true -cp <scratch>/acshod2.jar:<scratch> DeviceEnvProbe` を実行した。配布jar、CFR展開物、classはrepoへ入れず、結果はacs-evidence.jsonの数値として保持する。

37/273/930の2変種/939/1399でkeyboardとhost codepageが一致し、charsetも1399 raw65535→NVT32000を含め原版の値と一致した。legacy aliasesはACS有効UIの測定として扱わず、IBM iの受理やGUI既定全体もこのprobeでは判定しない。
