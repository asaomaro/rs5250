# 自作ACS wire probeの条件と再実行

IBM配布物は `/tmp/ts5250-rust-acs-reference/acshod2.jar`、CFR結果は同領域のwire-reference/decompiledと既存decompiledに置く。これら・class・hostの受信本文は追跡しない。下記JavaはACSのpublic/protected/private APIへ合成値を渡す自作ハーネスで、IBMの実装/コメントを写していない。

- `BaseEnvironment.setAcsPackage(true)`、ACS application singletonは起動しない。ECLSessionはloopbackの設定だけでcommunicationは開始しない。codepage37/KEY_US、表示session type2
- option matrixは実Telnet.receive/reset/negotiateを呼び、Transportの3引数sendを自作sinkで捕捉。初版のwriteOutputStream overrideだけではnull outputstream門番で無出力だったため、その試行を観測へ数えず捕捉位置を修正した。TCP/暗号化transportの試験とはしない
- 3070 optionケースは256 option×4 commandと、対応6 optionの長さ0〜4の全command列。2回の別JVMで同一。package=falseでも全観測が一致したが、正典の保存値はpackage=true
- NVT変換3072件は2画面寸法×6signed cursor×全256byte。実NVT初期化/変換/終端/flushを使い、DataStreamの受信byteを自作sinkで回収。合成GDSヘッダ10byteを分けてWTDを記録。画面適用や実紙の試験ではない
- namingはsynthetic computer/userをgetClientID overrideで供給。session名a、乱数開始位置1294/46654を注入し、12pattern×40要求を比較。実ホスト名・OS userを読まない。String uppercaseはLocale.ROOT＋I-dot正規化。原版の同じ値/40回と全一致
- frame265件は両方向BINARYを先行成立し、実receiveのIAC/不正SBを観測。process_outboundをsinkへ替えてdata断片とEORを区別。空eventのシリアライズは[]であり、初期の[""]になる自作出力は修正して2回採り直した
- envはsyntheticだけ。4 printer宣言は原版wireと一致。cleartextの5例はconstructor後にsynthetic ssoType3/user/encrypted-passwordを注入したlegacy経路で、ACS GUIの通常のencrypted bypassを試験したものではない。PasswordCipherのString/char[]両経路の出力は同一だった。非ASCIIではCipher復号長/Charset buffer capacityのpaddingが混じり、孤立surrogateは?へ失われた。これを正常なUnicode認証の契約と誤認しない。実利用者の資格情報・host認証へは当てていない
- WireReplayはcaller-ownedの受信chunkをstdinから受ける。実機との通信はしない。実機から得た2つの受信系列はmemory/pipeだけで原版とACSへ渡し、応答各122byteの全一致という数値だけをlive-evidenceへ残した。比較するのは交渉、完全Session/画面/認証/本物のACS socketではない

```sh
java -m jdk.compiler/com.sun.tools.javac.Main -cp <ACS-jar> <scratch>/WireOptionBatch.java
java -Djava.awt.headless=true -Dprobe.acsPackage=true -cp <ACS-jar>:<scratch> WireOptionBatch
```

Windowsはclasspath区切りをセミコロンにする。各probeを別JVMで2回実行し、case行をJSONとして読み、case数・全byte/値の一致を確かめてから保存する。通常Rust build/testから起動しない。根拠の数値はacs-*-observations.json、原版の新しい合成観測はoriginal-boundary-observations.jsonにある。

## 自作Javaソース

### WireOptionBatch

```java
import java.util.*;
import java.io.*;
import com.ibm.eNetwork.ECL.*;
import com.ibm.eNetwork.ECL.tn5250.*;
/** Synthetic option requests; captures at the transport boundary with no socket. */
public class WireOptionBatch {
 static class Capture extends NVT5250 {
  ByteArrayOutputStream out=new ByteArrayOutputStream();
  Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}
  public void send(byte[] b,int n,boolean f){out.write(b,0,n);}
  protected void process_EOR(boolean last){}
  int state(int option){return optstate[option];}
 }
 static String hex(byte[] b){StringBuilder s=new StringBuilder();for(byte v:b)s.append(String.format("%02x",v&255));return s.toString();}
 static void emit(Capture c,int option,int[] seq){
  c.reset();c.out.reset();StringBuilder states=new StringBuilder();
  for(int i=0;i<seq.length;i++){byte[] b={(byte)255,(byte)seq[i],(byte)option};c.receive(b,b.length);if(i>0)states.append(',');states.append(c.state(option));}
  System.out.println("case={\"option\":"+option+",\"commands\":"+Arrays.toString(seq)+",\"states\":["+states+"],\"response\":\""+hex(c.out.toByteArray())+"\"}");
 }
 public static void main(String[]args)throws Exception{
  com.ibm.eNetwork.HOD.common.BaseEnvironment.setAcsPackage(Boolean.getBoolean("probe.acsPackage"));
  Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");
  Capture c=new Capture(new ECLSession(p));
  for(int option=0;option<256;option++)for(int cmd=251;cmd<=254;cmd++)emit(c,option,new int[]{cmd});
  for(int option:new int[]{0,1,3,24,25,39})for(int depth=0;depth<=4;depth++){
   int count=1<<(2*depth);
   for(int code=0;code<count;code++){int value=code;int[] seq=new int[depth];for(int i=0;i<depth;i++){seq[i]=251+(value&3);value>>=2;}emit(c,option,seq);}
  }
  System.exit(0);
 }
}
```

### WireFrameBatch

```java
import java.util.*;import java.io.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Own malformed-control probe; observations are captured bytes and EOR events only. */
public class WireFrameBatch {
 static class Capture extends NVT5250 {
  ByteArrayOutputStream out=new ByteArrayOutputStream();List<String> events=new ArrayList<>();
  Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}
  public void send(byte[] b,int n,boolean f){out.write(b,0,n);}
  protected void process_outbound(short[] b,int a,int n){StringBuilder x=new StringBuilder();for(int i=a;i<a+n;i++)x.append(String.format("%02x",b[i]&255));events.add("data:"+x);}
  protected void process_EOR(boolean last){events.add("eor");}
 }
 static String hex(byte[] b){StringBuilder x=new StringBuilder();for(byte v:b)x.append(String.format("%02x",v&255));return x.toString();}
 static byte[] bytes(int[] a){byte[] b=new byte[a.length];for(int i=0;i<a.length;i++)b[i]=(byte)a[i];return b;}
 static void emit(Capture c,String id,int[] input){c.reset();byte[] prefix=bytes(new int[]{255,253,0,255,251,0});c.receive(prefix,prefix.length);c.out.reset();c.events.clear();String error="";try{byte[] b=bytes(input);c.receive(b,b.length);}catch(Throwable e){error=e.getClass().getSimpleName();}System.out.println("case={\"id\":\""+id+"\",\"input\":"+Arrays.toString(input)+",\"response\":\""+hex(c.out.toByteArray())+"\",\"events\":"+(c.events.isEmpty()?"[]":"[\""+String.join("\",\"",c.events)+"\"]")+",\"error\":\""+error+"\"}");}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");Capture c=new Capture(new ECLSession(p));
  for(int command=0;command<256;command++)emit(c,"iac-"+command,new int[]{65,255,command,66,255,239});
  for(int command:new int[]{239,241,250,251,252,253,254,245,249})emit(c,"sb-iac-"+command,new int[]{255,250,24,1,255,command,0,255,240});
  System.exit(0);
 }
}
```

### WireRouteProbe

```java
import java.util.*;
import java.io.*;
import com.ibm.eNetwork.ECL.*;
import com.ibm.eNetwork.ECL.tn5250.*;
/** Own data sink records generated bytes, never starts communications. */
public class WireRouteProbe {
 static class Sink extends DataStream {
  List<Integer> data=new ArrayList<>();
  Sink(ECLSession s){super(s,s.GetPS());}
  public int receive(short[] b,int a,int n){for(int i=a;i<a+n;i++)data.add(b[i]&255);return 0;}
  String take(){StringBuilder t=new StringBuilder();for(int b:data)t.append(String.format("%02x",b));data.clear();return t.toString();}
 }
 static class Probe extends NVT5250 {
  ByteArrayOutputStream out=new ByteArrayOutputStream();
  Probe(ECLSession s,Sink d){super("IBM-3179-2",s,s.GetPS(),d);socketClosed=false;}
  public void send(byte[] b,int n,boolean f){out.write(b,0,n);}
  protected void process_EOR(boolean last){}
  String states(){return optstate[0]+","+optstate[25];}
 }
 static ECLSession session()throws Exception{com.ibm.eNetwork.HOD.common.BaseEnvironment.setAcsPackage(Boolean.getBoolean("probe.acsPackage"));Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");return new ECLSession(p);}
 public static void main(String[]args)throws Exception {
  ECLSession s=session();Sink d=new Sink(s);Probe p=new Probe(s,d);
  byte[] msg=new byte[]{65,66,67};p.receive(msg,msg.length);System.out.println("initial states="+p.states()+" data="+d.take());
  byte[] cmd=new byte[]{(byte)255,(byte)253,0};p.receive(cmd,cmd.length);p.receive(msg,msg.length);System.out.println("do states="+p.states()+" data="+d.take());
  cmd=new byte[]{(byte)255,(byte)251,0};p.receive(cmd,cmd.length);p.receive(msg,msg.length);System.out.println("both states="+p.states()+" data="+d.take());
  System.exit(0);
 }
}
```

### NvtBatch

```java
import java.util.*;import java.io.*;import java.lang.reflect.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Own synthetic converter observation. Generated datastream bytes are captured in memory. */
public class NvtBatch {
 static class Sink extends DataStream {
  ByteArrayOutputStream data=new ByteArrayOutputStream();
  Sink(ECLSession s){super(s,s.GetPS());}
  public int receive(short[] b,int a,int n){for(int i=a;i<a+n;i++)data.write(b[i]&255);return 0;}
 }
 static class Probe extends NVT5250 {
  Probe(ECLSession s,Sink d){super("IBM-3179-2",s,s.GetPS(),d);}
  protected void process_EOR(boolean last){}
  void convert(byte[] input,int cursor,int cols,int rows)throws Exception{
   CursorPos=cursor;base_cols=cols;base_rows=rows;short[] b=new short[input.length];for(int i=0;i<b.length;i++)b[i]=(short)(input[i]&255);
   NVT_initialize_outbound();NVT_process_outbound(b,0,b.length);NVT_terminate_outbound();Method m=NVT5250.class.getDeclaredMethod("flush");m.setAccessible(true);m.invoke(this);
  }
  int cursor(){return CursorPos;}
 }
 static String hex(byte[] b,int start){StringBuilder x=new StringBuilder();for(int i=start;i<b.length;i++)x.append(String.format("%02x",b[i]&255));return x.toString();}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");ECLSession s=new ECLSession(p);Sink d=new Sink(s);Probe n=new Probe(s,d);
  for(int[] size:new int[][]{{80,24},{132,27}})for(int cursor:new int[]{-1,0,1,size[0]-1,size[0],size[0]*size[1]-1})for(int b=0;b<256;b++){
   d.data.reset();n.convert(new byte[]{(byte)b},cursor,size[0],size[1]);System.out.println("case={\"cols\":"+size[0]+",\"rows\":"+size[1]+",\"cursor\":"+cursor+",\"input\":["+b+"],\"next_cursor\":"+n.cursor()+",\"wtd\":\""+hex(d.data.toByteArray(),10)+"\"}");
  }
  System.exit(0);
 }
}
```

### DeviceNameProbe

```java
import java.util.*;
import java.lang.reflect.*;
import com.ibm.eNetwork.ECL.*;
import com.ibm.eNetwork.ECL.tn5250.*;
import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Synthetic naming environment; never consults real computer/user names. */
public class DeviceNameProbe {
 static class Names extends AutoDeviceName5250 {
  Names(ECLSession s){super(s);}
  public String getClientID(String key){return key.equalsIgnoreCase("COMPN")?"COMPUTER012345":"PERSON012345";}
 }
 static void set(Object x,String name,Object value)throws Exception{Field f=AutoDeviceName5250.class.getDeclaredField(name);f.setAccessible(true);f.set(x,value);}
 static String units(String s){StringBuilder out=new StringBuilder("[");for(int i=0;i<s.length();i++){if(i>0)out.append(',');out.append((int)s.charAt(i));}return out.append(']').toString();}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");p.setProperty(ECLSession.SESSION_NAME,"a");ECLSession s=new ECLSession(p);
  String[] patterns={"term","T%*","T%*&USERN","T%*+&USERN","X&COMPN","X+&COMPN","DEV=","DEV==","DEV===","\ud83d\ude00%*","\u00df\u0130%","ABCDEFGHI*"};
  for(String pattern:patterns){Names n=new Names(s);set(n,"randomStart2",1294);set(n,"randomStart3",46654);System.out.print("case={\"pattern\":"+units(pattern)+",\"names\":[");for(int i=0;i<40;i++){if(i>0)System.out.print(',');System.out.print(units(n.getAutoDeviceName(pattern).toUpperCase(Locale.ROOT).replace('\u0130','I')));}System.out.println("]}");}
  System.exit(0);
 }
}
```

### WireEnvProbe

```java
import java.util.*;
import java.io.*;
import java.lang.reflect.*;
import com.ibm.eNetwork.ECL.*;
import com.ibm.eNetwork.ECL.tn5250.*;
import com.ibm.eNetwork.HOD.common.*;
/** Own harness uses synthetic identity and captures sends without IO. */
public class WireEnvProbe {
 static class Capture extends NVT5250 {
  ByteArrayOutputStream out=new ByteArrayOutputStream();
  Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}
  public void send(byte[] b,int n,boolean f){out.write(b,0,n);}
  void request(){short[] b=new short[64];b[0]=39;b[1]=1;b[2]=0;b[3]=3;Process_SB_NEW_ENVIRONMENT_SEND(b,1,3);}
 }
 static void field(Object x,String name,Object value)throws Exception{Field f=NVT5250.class.getDeclaredField(name);f.setAccessible(true);f.set(x,value);}
 static String units(String s){StringBuilder t=new StringBuilder("[");for(int i=0;i<s.length();i++){if(i>0)t.append(',');t.append((int)s.charAt(i));}return t.append(']').toString();}
 static String hex(byte[] b){StringBuilder t=new StringBuilder();for(byte x:b)t.append(String.format("%02x",x&255));return t.toString();}
 static Properties props(){Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");return p;}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);
  String[][] auth={{"USER","Test123"},{"USER","Test\u00e9"},{"USER","Test\ud83d\ude00"},{"USER","Test\ud800"},{"US\u0001ER","Test123"}};
  for(int i=0;i<auth.length;i++){
   ECLSession s=new ECLSession(props());Capture c=new Capture(s);field(c,"ssoType",3);field(c,"bypassSignonId",auth[i][0]);field(c,"bypassSignonPw",new String(PasswordCipher.encrypt(auth[i][1].toCharArray())));c.request();
   System.out.println("case={\"kind\":\"auth\",\"id\":"+i+",\"user\":"+units(auth[i][0])+",\"password\":"+units(auth[i][1])+",\"response\":\""+hex(c.out.toByteArray())+"\"}");
  }
  for(int group=0;group<4;group++){
   Properties p=props();boolean db=group%2==1;boolean hpt=group>=2;p.setProperty(ECLSession.SESSION_TYPE,"6");p.setProperty(ECLSession.SESSION_CODE_PAGE,db?"939":"37");p.setProperty("codePageKey",db?"KEY_JAPAN_ENGLISH_EX":"KEY_US");p.setProperty("hostPrintTransform",String.valueOf(hpt));p.setProperty("messageQueue","QSYSOPR");p.setProperty("messageLibrary","*LIBL");p.setProperty("hostFont","11");p.setProperty("useCustomizingObject","false");p.setProperty("printerModel","*MODEL_SUFFIX");p.setProperty("asciiCodePage899","false");p.setProperty("drawer1","00");p.setProperty("drawer2","00");p.setProperty("envelopeHopper","00");
   ECLSession s=new ECLSession(p);Capture c=new Capture(s);c.request();System.out.println("case={\"kind\":\"printer\",\"dbcs\":"+db+",\"hpt\":"+hpt+",\"response\":\""+hex(c.out.toByteArray())+"\"}");
  }
  System.exit(0);
 }
}
```

### PasswordEncodingProbe

```java
import java.nio.*;import java.nio.charset.*;import java.util.*;import com.ibm.eNetwork.HOD.common.PasswordCipher;
public class PasswordEncodingProbe {
 public static void main(String[]args){for(String s:new String[]{"Test123","Test\u00e9","Test\ud83d\ude00","Test\ud800"}){char[] d=PasswordCipher.decrypt(PasswordCipher.encrypt(s.toCharArray()));ByteBuffer b=Charset.defaultCharset().encode(CharBuffer.wrap(d));System.out.println("case inputUnits="+s.length()+" decryptedUnits="+d.length+" capacity="+b.capacity()+" limit="+b.limit()+" bytes="+Arrays.toString(b.array()));}System.exit(0);}
}
```

### WireReplay

```java
import java.util.*;import java.io.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Replays caller-owned bytes in memory, without connecting to any host. */
public class WireReplay {
 static class Capture extends NVT5250 {
  List<byte[]> writes=new ArrayList<>();int blocks=0,eors=0;
  Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}
  public void send(byte[] b,int n,boolean f){writes.add(Arrays.copyOf(b,n));}
  protected void process_outbound(short[] b,int a,int n){blocks++;}
  protected void process_EOR(boolean last){eors++;}
 }
 static String hex(byte[] b){StringBuilder x=new StringBuilder();for(byte v:b)x.append(String.format("%02x",v&255));return x.toString();}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");Capture c=new Capture(new ECLSession(p));
  BufferedReader r=new BufferedReader(new InputStreamReader(System.in));String line;int total=0;
  while((line=r.readLine())!=null){if(line.length()>2097152||line.length()%2!=0)throw new IllegalArgumentException();total+=line.length()/2;if(total>1048576)throw new IllegalArgumentException();byte[] b=new byte[line.length()/2];for(int i=0;i<b.length;i++)b[i]=(byte)Integer.parseInt(line.substring(2*i,2*i+2),16);c.receive(b,b.length);}
  for(byte[] b:c.writes)System.out.println("response="+hex(b));System.out.println("summary blocks="+c.blocks+" eors="+c.eors);System.exit(0);
 }
}
```

### DeviceEdgeProbe

負roomの2pattern（ABCDEFGHIJK&USERN / ABCDEFGHIJK+&COMPN）は別JVM2回ともStringIndexOutOfBoundsExceptionだった。正常な装置名として補完しない。

```java
import java.util.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
public class DeviceEdgeProbe {
 static class Names extends AutoDeviceName5250 {Names(ECLSession s){super(s);}public String getClientID(String key){return "SYNTHETIC012345";}}
 public static void main(String[]args)throws Exception{BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");ECLSession s=new ECLSession(p);for(String pattern:new String[]{"ABCDEFGHIJK&USERN","ABCDEFGHIJK+&COMPN"}){try{String result=new Names(s).getAutoDeviceName(pattern);System.out.println("case pattern="+pattern+" result="+result);}catch(Exception e){System.out.println("case pattern="+pattern+" error="+e.getClass().getSimpleName());}}System.exit(0);}
}
```

### EnvironmentEdges

```java
import java.util.*;import java.io.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
public class EnvironmentEdges {
 static class Capture extends NVT5250 {ByteArrayOutputStream out=new ByteArrayOutputStream();Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}public void send(byte[] b,int n,boolean f){out.write(b,0,n);}void request(int[] input){short[] b=new short[Math.max(64,input.length+1)];for(int i=0;i<input.length;i++)b[i]=(short)input[i];Process_SB_NEW_ENVIRONMENT_SEND(b,1,input.length-1);}}
 static String hex(byte[] b){StringBuilder x=new StringBuilder();for(byte v:b)x.append(String.format("%02x",v&255));return x.toString();}
 static int[] request(String name,int[] seed){int[] out=new int[3+name.length()+seed.length+2];out[0]=39;out[1]=1;out[2]=3;for(int i=0;i<name.length();i++)out[3+i]=name.charAt(i);for(int i=0;i<seed.length;i++)out[3+name.length()+i]=seed[i];out[out.length-2]=0;out[out.length-1]=3;return out;}
 public static void main(String[]args)throws Exception{BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");Capture c=new Capture(new ECLSession(p));int[][] inputs={request("IBMRSEED",new int[]{16,0,17,3,18,2,255,19}),request("IBMRSEED",new int[]{3,65,66,0,67,68,69,70}),request("DEVNAME_EXTRA",new int[]{}),request("KBDTYPE_EXTRA",new int[]{})};for(int i=0;i<inputs.length;i++){c.out.reset();c.request(inputs[i]);System.out.println("case={\"id\":"+i+",\"input\":"+Arrays.toString(inputs[i])+",\"response\":\""+hex(c.out.toByteArray())+"\"}");}System.exit(0);}
}
```

### ModeBoundaryProbe

```java
import java.util.*;import java.io.*;import java.lang.reflect.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
public class ModeBoundaryProbe {
 static class Capture extends NVT5250 {ByteArrayOutputStream out=new ByteArrayOutputStream();Capture(ECLSession s,DataStream d){super("IBM-3179-2",s,s.GetPS(),d);}public void send(byte[] b,int n,boolean f){out.write(b,0,n);}int mode(){return optstate[0];}}
 static void set(Object x,String name,Object value)throws Exception{Class<?> c=x.getClass();while(c!=null){try{Field f=c.getDeclaredField(name);f.setAccessible(true);f.set(x,value);return;}catch(NoSuchFieldException e){c=c.getSuperclass();}}throw new NoSuchFieldException(name);}
 static String hex(byte[] b){StringBuilder x=new StringBuilder();for(byte v:b)x.append(String.format("%02x",v&255));return x.toString();}
 public static void main(String[]args)throws Exception{BaseEnvironment.setAcsPackage(true);for(int cut:new int[]{0,5,10}){Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");ECLSession s=new ECLSession(p);DataStream d=s.GetPS().GetDS();Capture n=new Capture(s,d);set(d,"tn",n);set(d,"aTransport",n);byte[] hello={(byte)255,(byte)253,0,(byte)255,(byte)251,0};n.receive(hello,hello.length);n.out.reset();byte[] record={0,10,18,(byte)160,0,0,4,0,0,0};String error="";try{if(cut>0)n.receive(Arrays.copyOf(record,cut),cut);byte[] off={(byte)255,(byte)252,0};n.receive(off,off.length);byte[] text={66,(byte)255,(byte)239};n.receive(text,text.length);byte[] on={(byte)255,(byte)251,0};n.receive(on,on.length);byte[] last={0,10,18,(byte)160,0,0,4,0,0,0,(byte)255,(byte)239};n.receive(last,last.length);}catch(Throwable e){error=e.getClass().getSimpleName();}char[] screen=new char[s.GetPS().GetSize()];s.GetPS().GetScreen(screen,screen.length,ECLPS.TEXT_PLANE);int bs=0;for(char ch:screen)if(ch==66)bs++;System.out.println("case displayed_b="+bs+" cut="+cut+" state="+n.mode()+" outgoing="+hex(n.out.toByteArray())+" error="+error+" cursor="+s.GetPS().GetCursorRow()+","+s.GetPS().GetCursorCol());}System.exit(0);}
}
```

### Utf16WireProbe

```java
import java.util.*;import java.io.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Deliberately synthetic Unicode field values, never sent to a host. */
public class Utf16WireProbe {
 static class Capture extends NVT5250 {ByteArrayOutputStream out=new ByteArrayOutputStream();Capture(String type,ECLSession s){super(type,s,s.GetPS(),null);}public void send(byte[] b,int n,boolean f){out.write(b,0,n);}void variable(String name){short[] b=new short[64];b[0]=39;b[1]=1;b[2]=3;for(int i=0;i<name.length();i++)b[i+3]=(short)name.charAt(i);Process_SB_NEW_ENVIRONMENT_SEND(b,1,2+name.length());}}
 static String hex(byte[] b){StringBuilder x=new StringBuilder();for(byte v:b)x.append(String.format("%02x",v&255));return x.toString();}
 static String units(String s){StringBuilder x=new StringBuilder("[");for(int i=0;i<s.length();i++){if(i>0)x.append(',');x.append((int)s.charAt(i));}return x.append(']').toString();}
 static ECLSession session()throws Exception{Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");return new ECLSession(p);}
 public static void main(String[]args)throws Exception{BaseEnvironment.setAcsPackage(true);for(String value:new String[]{"A\ud83d\ude00B","A\ud800B","A\uffffB"}){for(String field:new String[]{"terminal","device","associated"}){ECLSession s=session();if(field.equals("device"))s.SetWorkstationID(value);if(field.equals("associated"))s.setAssociatedDeviceName(value);Capture c=new Capture(field.equals("terminal")?value:"IBM-3179-2",s);if(field.equals("terminal")){byte[] b={(byte)255,(byte)250,24,1,(byte)255,(byte)240};c.receive(b,b.length);}else c.variable(field.equals("device")?"DEVNAME":"IBMASSOCPRT");System.out.println("case={\"field\":\""+field+"\",\"value\":"+units(value)+",\"response\":\""+hex(c.out.toByteArray())+"\"}");}}System.exit(0);}
}
```

### IacFieldDecodeProbe

```java
import java.io.*;import java.util.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
public class IacFieldDecodeProbe {
 static class Receiver extends NVT5250 {int accepted=0;Receiver(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}public void send(byte[] b,int n,boolean f){}protected void Process_SB_TERMINAL_TYPE_IS(short[] b,int a,int n){accepted++;}protected void Process_SB_NEW_ENVIRONMENT_IS(short[] b,int a,int n){accepted++;}protected void process_outbound(short[]b,int a,int n){}protected void process_EOR(boolean last){}}
 public static void main(String[]args)throws Exception{BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");BufferedReader input=new BufferedReader(new InputStreamReader(System.in));String line;int id=0;while((line=input.readLine())!=null){Receiver r=new Receiver(new ECLSession(p));byte[] b=new byte[line.length()/2];for(int i=0;i<b.length;i++)b[i]=(byte)Integer.parseInt(line.substring(2*i,2*i+2),16);r.receive(b,b.length);System.out.println("case={\"id\":"+(id++)+",\"accepted_subnegotiations\":"+r.accepted+"}");}System.exit(0);}
}
```


## T4追加: missing/empty/Unicode keyword

自作providerでnull/空/合成値を供給し、通常USERN・long-sを含むkeyword・5個のsharp-sのunknown keywordを測る。別JVM2回、原版Node2回の9case×3nameが一致。実機/OSの利用者名・機械名を使わずloopback設定のcoreだけを呼ぶ。結果はacs-device-missing-observations.json。以下はIBMコードではなく自作harness。

```java
import java.util.*;
import com.ibm.eNetwork.ECL.*;
import com.ibm.eNetwork.ECL.tn5250.*;
import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Own synthetic provider: no host communication, no local identity lookup. */
public class DeviceMissingProbe {
 static class Names extends AutoDeviceName5250 {
  final String value;Names(ECLSession session,String v){super(session);value=v;}
  public String getClientID(String key){return value;}
 }
 static String units(String value){StringJoiner j=new StringJoiner(",","[","]");for(int i=0;i<value.length();i++)j.add(Integer.toString(value.charAt(i)));return j.toString();}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");p.setProperty(ECLSession.SESSION_NAME,"a");ECLSession session=new ECLSession(p);
  StringJoiner all=new StringJoiner(",","[","]");
  for(String pattern:new String[]{"&USERN","&u\u017fern","&\u00df\u00df\u00df\u00df\u00df"})for(String value:new String[]{null,"","SYNTH"}){Names names=new Names(session,value);StringJoiner outputs=new StringJoiner(",","[","]");for(int i=0;i<3;i++)outputs.add(units(names.getAutoDeviceName(pattern).toUpperCase(Locale.ROOT).replace('\u0130','I')));all.add("{\"pattern\":"+units(pattern)+",\"provider\":"+(value==null?"null":units(value))+",\"names\":"+outputs+"}");}
  System.out.println(all.toString());System.exit(0);
 }
}
```


## T6追加: USERの単位・制御byte・uppercase後の長さ

実receive入口でVAR USERを要求。serialized段は既に正規化した値をinjectし、constructor段はssoEnabled/propertiesを通す。各段を別JVM2回、原版を別Node2回、受信側ACSも別JVM2回。15caseの数値と独立native targetをacs-user-observationsへ保存。receiverはSB配送だけでホスト認証の検証ではない。最初の自作protected-handler呼出は長さ引数が誤り、public receiveへ改めたため採用しない。以下は自作harnessのみ。

```java
import java.util.*;import java.io.*;import java.lang.reflect.*;
import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.*;
/** Synthetic USER serialization and constructor validation; never starts communication. */
public class UserWireProbe {
 static class Capture extends NVT5250 {ByteArrayOutputStream out=new ByteArrayOutputStream();Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}public void send(byte[] b,int n,boolean f){out.write(b,0,n);}void request(){byte[] b={(byte)255,(byte)250,39,1,0,85,83,69,82,(byte)255,(byte)240};receive(b,b.length);}}
 static Field field(String name)throws Exception{Field f=NVT5250.class.getDeclaredField(name);f.setAccessible(true);return f;}
 static Properties props(){Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");return p;}
 static String units(String v){if(v==null)return "null";StringJoiner j=new StringJoiner(",","[","]");for(int i=0;i<v.length();i++)j.add(Integer.toString(v.charAt(i)));return j.toString();}
 static String bytes(byte[]v){StringJoiner j=new StringJoiner(",","[","]");for(byte b:v)j.add(Integer.toString(b&255));return j.toString();}
 public static void main(String[]args)throws Exception{BaseEnvironment.setAcsPackage(true);StringJoiner all=new StringJoiner(",","[","]");
  for(String user:new String[]{"U\ud83d\ude00X","U\ud800X","U\udc00X","U\u0001X","U\u0003X","U\uffffX","U\u0100X","U X"}){Capture c=new Capture(new ECLSession(props()));field("ssoType").set(c,3);field("bypassSignonId").set(c,user);c.request();all.add("{\"stage\":\"serialized\",\"user\":"+units(user)+",\"response\":"+bytes(c.out.toByteArray())+"}");}
  for(String user:new String[]{"u","  u  ","u x","\u00df\u00df\u00df\u00df\u00df","\u00df\u00df\u00df\u00df\u00df\u00df","abcdefghijk","\u3000u\u3000"}){Properties p=props();p.setProperty("ssoEnabled","true");p.setProperty("ssoType","ssoBypassSignonClearText");p.setProperty("ssoBypassSignonUserid",user);p.setProperty("ssoBypassSignonPassword",new String(PasswordCipher.encrypt("Test123".toCharArray())));Capture c=new Capture(new ECLSession(p));c.request();all.add("{\"stage\":\"constructor\",\"user\":"+units(user)+",\"normalized\":"+units((String)field("bypassSignonId").get(c))+",\"auth_mode\":"+field("ssoType").get(c)+",\"response\":"+bytes(c.out.toByteArray())+"}");}
  System.out.println("cases="+all);System.exit(0);}
}
```


## T6追加: 代替password失敗時のVALUE印

server/client seedを別々に欠落させる2経路をactual ACS core/public receiveで各別JVM2回測る。両方ともSUBSPWのVALUE=1を残し値は空。原版もseed無し/Promise拒否の2経路を別Node2回確認。actual IBM i認証や資格情報は使わない。stderrのsynthetic crypto exceptionはbyte観測へ混ぜない。結果はacs-auth-failure-observations。以下は自作harnessのみ。

```java
import java.util.*;import java.io.*;import java.lang.reflect.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.*;
/** Own local core probe: provoke crypto failure by missing synthetic seed, never authenticate. */
public class AuthFailedMarkerProbe {
 static class Capture extends NVT5250{ByteArrayOutputStream out=new ByteArrayOutputStream();Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}public void send(byte[]b,int n,boolean f){out.write(b,0,n);}void request(){byte[] b={(byte)255,(byte)250,39,1,3,73,66,77,83,85,66,83,80,87,(byte)255,(byte)240};receive(b,b.length);}}
 static void set(Capture c,String key,Object v)throws Exception{Field f=NVT5250.class.getDeclaredField(key);f.setAccessible(true);f.set(c,v);}
 static String bytes(byte[]b){StringJoiner j=new StringJoiner(",","[","]");for(byte v:b)j.add(Integer.toString(v&255));return j.toString();}
 public static void main(String[]args)throws Exception{BaseEnvironment.setAcsPackage(true);StringJoiner all=new StringJoiner(",","[","]");for(String missing:new String[]{"serverSeed","clientSeed"}){Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");Capture c=new Capture(new ECLSession(p));set(c,"ssoType",4);set(c,"bypassSignonId","USER");set(c,"bypassSignonPw",new String(PasswordCipher.encrypt("Test123".toCharArray())));set(c,"passwordLevel",3);set(c,"serverSeed",new byte[]{1,2,3,4,5,6,7,8});set(c,"clientSeed",new byte[]{9,10,11,12,13,14,15,16});set(c,missing,null);c.request();all.add("{\"missing\":\""+missing+"\",\"response\":"+bytes(c.out.toByteArray())+"}");}System.out.println("cases="+all);System.exit(0);}
}
```


## T7: SB内全256 commandの追試

既存WireFrameBatchと同じ自作sink/先行duplex BINARYで全256値を観測した。別JVM2回の全出力が同じで、既存9行も全一致。出力はacs-sb-observations.jsonへ保存。unknown SB commandが続くoption byteを消費してSBへ戻ることを全値で確認した。standalone unknown IACの情報損失例外とは別の規則である。DS/画面や実ホストの観測ではない。通常build/testからJVMを起動しない。

```java
import java.util.*;import java.io.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Own malformed-control probe; observations are captured bytes and EOR events only. */
public class WireSbBatch {
 static class Capture extends NVT5250 {
  ByteArrayOutputStream out=new ByteArrayOutputStream();List<String> events=new ArrayList<>();
  Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}
  public void send(byte[] b,int n,boolean f){out.write(b,0,n);}
  protected void process_outbound(short[] b,int a,int n){StringBuilder x=new StringBuilder();for(int i=a;i<a+n;i++)x.append(String.format("%02x",b[i]&255));events.add("data:"+x);}
  protected void process_EOR(boolean last){events.add("eor");}
 }
 static String hex(byte[] b){StringBuilder x=new StringBuilder();for(byte v:b)x.append(String.format("%02x",v&255));return x.toString();}
 static byte[] bytes(int[] a){byte[] b=new byte[a.length];for(int i=0;i<a.length;i++)b[i]=(byte)a[i];return b;}
 static void emit(Capture c,String id,int[] input){c.reset();byte[] prefix=bytes(new int[]{255,253,0,255,251,0});c.receive(prefix,prefix.length);c.out.reset();c.events.clear();String error="";try{byte[] b=bytes(input);c.receive(b,b.length);}catch(Throwable e){error=e.getClass().getSimpleName();}System.out.println("case={\"id\":\""+id+"\",\"input\":"+Arrays.toString(input)+",\"response\":\""+hex(c.out.toByteArray())+"\",\"events\":"+(c.events.isEmpty()?"[]":"[\""+String.join("\",\"",c.events)+"\"]")+",\"error\":\""+error+"\"}");}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");Capture c=new Capture(new ECLSession(p));

  for(int command=0;command<256;command++)emit(c,"sb-iac-"+command,new int[]{255,250,24,1,255,command,0,255,240});
  System.exit(0);
 }
}
```


### WireSbCutBatch

別経路として全9byte入力の切断点0..9を全256値に適用（2,560分割）し、別JVM2回の出力が完全一致。各rowのresponse/data/EOR/errorはunsplitと一致した。count/digestと全一致結果をacs-sb-observationsへ記録し、同じ結果を繰り返すだけのrowは重複保存しない。

```java
import java.util.*;import java.io.*;import com.ibm.eNetwork.ECL.*;import com.ibm.eNetwork.ECL.tn5250.*;import com.ibm.eNetwork.HOD.common.BaseEnvironment;
/** Own malformed-control probe; observations are captured bytes and EOR events only. */
public class WireSbCutBatch {
 static class Capture extends NVT5250 {
  ByteArrayOutputStream out=new ByteArrayOutputStream();List<String> events=new ArrayList<>();
  Capture(ECLSession s){super("IBM-3179-2",s,s.GetPS(),null);}
  public void send(byte[] b,int n,boolean f){out.write(b,0,n);}
  protected void process_outbound(short[] b,int a,int n){StringBuilder x=new StringBuilder();for(int i=a;i<a+n;i++)x.append(String.format("%02x",b[i]&255));events.add("data:"+x);}
  protected void process_EOR(boolean last){events.add("eor");}
 }
 static String hex(byte[] b){StringBuilder x=new StringBuilder();for(byte v:b)x.append(String.format("%02x",v&255));return x.toString();}
 static byte[] bytes(int[] a){byte[] b=new byte[a.length];for(int i=0;i<a.length;i++)b[i]=(byte)a[i];return b;}
 static void emit(Capture c,String id,int[] input,int cut){c.reset();byte[] prefix=bytes(new int[]{255,253,0,255,251,0});c.receive(prefix,prefix.length);c.out.reset();c.events.clear();String error="";try{byte[] b=bytes(input);c.receive(Arrays.copyOfRange(b,0,cut),cut);c.receive(Arrays.copyOfRange(b,cut,b.length),b.length-cut);}catch(Throwable e){error=e.getClass().getSimpleName();}System.out.println("case={\"id\":\""+id+"\",\"input\":"+Arrays.toString(input)+",\"response\":\""+hex(c.out.toByteArray())+"\",\"events\":"+(c.events.isEmpty()?"[]":"[\""+String.join("\",\"",c.events)+"\"]")+",\"error\":\""+error+"\"}");}
 public static void main(String[]args)throws Exception{
  BaseEnvironment.setAcsPackage(true);Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"2");p.setProperty(ECLSession.SESSION_CODE_PAGE,"37");p.setProperty("codePageKey","KEY_US");Capture c=new Capture(new ECLSession(p));

  for(int command=0;command<256;command++)for(int cut=0;cut<=9;cut++)emit(c,"sb-iac-"+command+"-cut-"+cut,new int[]{255,250,24,1,255,command,0,255,240},cut);
  System.exit(0);
 }
}
```


## T8: private live三者比較（Rustは両OS）

ルートは移行先の.env.verifyを先に読み、秘密ファイルはNodeの--env-fileで渡すだけで表示/複写しない。下記outside wrapperは元Telnet transportだけでTCPへ接続し、最初のrecordで終了を要求する。同じchunkの残りも元実装が処理するため、今回2recordだった。raw受信/応答/recordはmemoryとchild stdin/stdout pipeのみ、結果はlive-evidenceの匿名件数/一致に限定する。Java WireReplayは上記自作harness、Rustはfreeze済みwire_probeを両OSで明示起動。Rust子のPATHにはNodeを含めない。表示交渉のreplayであり、Windows直接socket/認証/描画/host job CCSIDの測定へ読み替えない。

T1は各5chunk、今回T8は各6chunkで、いずれも合計1,017byte/2record/8応答122byte。chunk件数を固定条件や新旧のbyte不一致と解釈せず、各runで実際に受信した分割をそのまま各coreへ渡した。NVT eventは0件なのでlive NVT実データの証拠にはしない。

```javascript
// Own private verification harness. Host bytes stay in memory/child pipes; only anonymous counts escape.
import net from 'node:net';
import {execFileSync} from 'node:child_process';
import {TelnetLayer} from '/workspaces/ts5250/packages/tn5250/dist/telnet/telnet.js';

const host=process.env.PUB400_HOST??process.env.AS400_HOST;
const clean={PATH:'/no-node-runtime'};
const java='/usr/bin/java';
const powershell='/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe';
const ps=String.raw`
$ErrorActionPreference='Stop'
$binary=Join-Path $env:LOCALAPPDATA 'ts5250-rust-verification\target\debug\examples\wire_probe.exe'
$inputJson=[Console]::In.ReadToEnd()
$env:PATH='C:\no-node-runtime'
$inputJson | & $binary
exit $LASTEXITCODE
`;
const runChild=(file,args,input)=>execFileSync(file,args,{input,env:clean,stdio:['pipe','pipe','pipe'],timeout:30000,maxBuffer:8388608});
const eq=(a,b)=>a.length===b.length&&a.every((v,i)=>Buffer.from(v).equals(Buffer.from(b[i])));
let stage='config';
try {
 if(!host)throw Error();
 for(let run=1;run<=2;run++){
  const chunks=[],writes=[],records=[],nvt=[];
  let received=0;
  stage='handshake';
  await new Promise((resolve,reject)=>{
   const socket=net.createConnection({host,port:23});
   const timer=setTimeout(()=>{socket.destroy();reject(Error());},15000);
   const transport={
    send(data){const bytes=Buffer.from(data);writes.push(bytes);socket.write(bytes);},
    close(){socket.end();},
    onData(fn){socket.on('data',data=>{
     received+=data.length;
     if(received>1048576){socket.destroy();reject(Error());return;}
     chunks.push(Buffer.from(data));fn(data);
    });},
    onClose(fn){socket.on('close',()=>fn('closed'));},
    onError(fn){socket.on('error',fn);}
   };
   const layer=new TelnetLayer(transport,{terminalType:'IBM-3179-2',kbdType:'USB',codePage:37,charSet:697});
   layer.onRecord(data=>{records.push(Buffer.from(data));if(records.length===1)socket.end();});
   layer.onNvtText(data=>nvt.push(Buffer.from(data)));
   layer.onClose(()=>{clearTimeout(timer);if(records.length)resolve();else reject(Error());});
   layer.onError(()=>{clearTimeout(timer);reject(Error());});
  });
  stage='acs-replay';
  const acsText=runChild(java,['-Djava.awt.headless=true','-cp','/tmp/ts5250-rust-acs-reference/acshod2.jar:/tmp/ts5250-rust-acs-reference/wire-reference','WireReplay'],chunks.map(c=>c.toString('hex')).join('\n')+'\n').toString();
  const acs=[...acsText.matchAll(/^response=([0-9a-f]*)$/gm)].map(m=>Buffer.from(m[1],'hex'));
  const job={jobs:[{family:'engine',options:{terminal_type:[...Buffer.from('IBM-3179-2')],kbd_type:[...Buffer.from('USB')],code_page:37,char_set:697,send_conf_rec:true},steps:chunks.map(c=>({op:'feed',bytes:[...c]}))}]};
  const input=JSON.stringify(job);
  const metrics={};
  for(const os of ['linux','windows']){
   stage=`rust-${os}`;
   const raw=os==='linux'?runChild('/workspaces/ts5250-rust/target/debug/examples/wire_probe',[],input):runChild(powershell,['-NoProfile','-NonInteractive','-Command',ps],input);
   const result=JSON.parse(raw.toString());
   const steps=result.results[0].steps;
   if(steps.length!==chunks.length||steps.some(s=>s.error||s.closed||s.discarded))throw Error();
   const events=steps.flatMap(s=>s.events);
   if(events.some(e=>!['send','record','nvt_text'].includes(e.kind)))throw Error();
   const sends=events.filter(e=>e.kind==='send').map(e=>Buffer.from(e.bytes));
   const rustRecords=events.filter(e=>e.kind==='record').map(e=>Buffer.from(e.bytes));
   const rustNvt=events.filter(e=>e.kind==='nvt_text').map(e=>Buffer.from(e.bytes));
   if(!eq(sends,writes)||!eq(rustRecords,records)||!eq(rustNvt,nvt))throw Error();
   metrics[os]={response_messages:sends.length,response_bytes:Buffer.concat(sends).length,records:rustRecords.length,nvt_events:rustNvt.length,ordered_original_frames_equal:true,original_record_bytes_equal:true,original_nvt_bytes_equal:true,node_free_path:true};
  }
  if(!eq(acs,writes))throw Error();
  process.stdout.write(JSON.stringify({run,configured_ccsid:37,network_chunks:chunks.length,received_bytes:received,records:records.length,nvt_events:nvt.length,original_response_messages:writes.length,acs_response_messages:acs.length,original_response_bytes:Buffer.concat(writes).length,acs_response_bytes:Buffer.concat(acs).length,acs_ordered_original_frames_equal:true,rust:metrics,automatic_signon:false,contents_or_identifiers_saved:false,host_assets_explicitly_created:false,host_assets_explicitly_modified:false})+'\n');
 }
} catch {
 process.stdout.write(JSON.stringify({ok:false,stage})+'\n');
 process.exitCode=1;
}
```
