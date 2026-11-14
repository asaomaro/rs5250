# ACS SCSの自作合成probe

IBM配布物の実クラスを呼ぶための自作ハーネス。IBMのコード/コメントは転記していない。配布jarとCFR成果物は追跡しない。ソースにloopbackだけを設定し、通信開始・PrinterJob.print・Printerのopen/closeは呼ばない。実機spoolの入力はstdinで渡しsummary数値だけを得る。

`PrintSCS5250JPS` の既定JPS文脈に合わせ `SESSION_TYPE=6` / `jpsUse=true` とする。jpsUseが無い場合CodePageが別変換を選ぶことを原典で確かめたため、初回の誤条件は採用していない。JPSのprivate collection初期化はprobe用で、実アプリの接続/印刷初期化と同じだとは主張しない。parserと別command描画を比較する。末尾pendingとFFで確定したpageは分ける。

```sh
java -m jdk.compiler/com.sun.tools.javac.Main -cp <ACS-jar> <scratch>/ScsProbe.java
java -Djava.awt.headless=true -cp <ACS-jar>:<scratch> ScsProbe c1 ff c2
```

Windowsではclasspath区切りをセミコロンへ読み替える。原版の0xFF無視に対し、jpsUse=trueの実クラスは空白1桁を返し、描画位置も3文字分進む。数値はacs-evidence.json、実機の匿名化数値はlive-evidence.jsonに保存した。実プリンターへ紙を出した結果ではない。

```java
import java.util.*;
import java.lang.reflect.*;
import com.ibm.eNetwork.ECL.*;
import com.ibm.eNetwork.ECL.print.*;
import com.ibm.eNetwork.ECL.tn5250p.*;
import com.ibm.eNetwork.HOD.acs.jps.*;
public class ScsProbe {
 static class LocalPrinter extends Printer {
  LocalPrinter(Properties p)throws Exception {super(p);}
  protected void setLUType(){}
  protected int getPrintHostDataIndex(){return 0;}
 }
 static Field field(Class<?> c,String n)throws Exception {for(;c!=null;c=c.getSuperclass())try{Field f=c.getDeclaredField(n);f.setAccessible(true);return f;}catch(NoSuchFieldException e){}throw new NoSuchFieldException(n);}
 static void set(Object o,String n,Object v)throws Exception{field(o.getClass(),n).set(o,v);}
 static Object get(Object o,String n)throws Exception{return field(o.getClass(),n).get(o);}
 public static void main(String[]args)throws Exception{
  Properties p=new Properties();p.setProperty(ECLSession.SESSION_HOST,"127.0.0.1");p.setProperty(ECLSession.SESSION_TYPE,"6");String cp=System.getProperty("probe.ccsid","37");p.setProperty(ECLSession.SESSION_CODE_PAGE,cp.equals("290")?"930":cp);p.setProperty("codePageKey",cp.equals("290")?"KEY_JAPAN_KATAKANA":cp.equals("273")?"KEY_GERMANY":cp.equals("930")?"KEY_JAPAN_KATAKANA_EX":cp.equals("1399")?"KEY_JAPAN_ENGLISH_EX_EURO":cp.equals("939")?"KEY_JAPAN_ENGLISH_EX":"KEY_US");p.setProperty("printDestination","false");p.setProperty("jpsUse","true");
  LocalPrinter printer=new LocalPrinter(p);
  PrintSCS5250JPS decoder=new PrintSCS5250JPS(null,printer,null,null);
  System.out.println("codepage="+((com.ibm.eNetwork.HOD.common.CodePage)get(decoder,"m_cp")).getCodePage()+" property="+printer.getProperties().getProperty(ECLSession.SESSION_CODE_PAGE));
  set(decoder,"m_commands",new ArrayList<JPSCommand>());set(decoder,"m_states",new Vector<JPSState>());set(decoder,"m_altChars",new Vector<int[]>());
  Class<?> pages=Class.forName("com.ibm.eNetwork.ECL.tn5250p.PrintSCS5250JPS$JPSPageList");Constructor<?> ctor=pages.getDeclaredConstructors()[0];ctor.setAccessible(true);set(decoder,"m_pages",ctor.newInstance());
  byte[] data;if(args.length==1&&args[0].equals("--stdin"))data=System.in.readAllBytes();else {data=new byte[args.length];for(int i=0;i<args.length;i++)data[i]=(byte)Integer.parseInt(args[i],16);}
  set(decoder,"scsBuffer",data);set(decoder,"currentIndex",0);set(decoder,"remainingLength",data.length);
  Method run=decoder.getClass().getDeclaredMethod("processSCS");run.setAccessible(true);run.invoke(decoder);
  System.out.println("remaining="+get(decoder,"remainingLength"));
  if(Boolean.getBoolean("probe.summary")){
   List<?> completed=(List<?>)get(get(decoder,"m_pages"),"m_pages");
   int units=0,commandCount=0,rendered=0;
   for(Object page:completed)for(JPSCommand c:(JPSCommand[])get(page,"m_commands")){commandCount++;if(c instanceof JPSPrintableCharacters)units+=((JPSPrintableCharacters)c).getPrintableCharacters().length();}
   java.awt.image.BufferedImage paper=new java.awt.image.BufferedImage(800,1200,java.awt.image.BufferedImage.TYPE_INT_RGB);
   java.awt.Graphics2D graphics=paper.createGraphics();
   java.awt.print.PageFormat format=new java.awt.print.PageFormat();
   for(int i=0;i<completed.size();i++)if(decoder.print(graphics,format,i)==java.awt.print.Printable.PAGE_EXISTS)rendered++;
   int nextPage=decoder.print(graphics,format,completed.size());graphics.dispose();
   System.out.println("next_page_result="+nextPage);
   System.out.println("completed_pages="+completed.size()+" rendered_pages="+rendered+" commands="+commandCount+" printable_units="+units+" pending_commands="+((List<?>)get(decoder,"m_commands")).size());
   System.exit(0);
  }
  for(Object page:(List<?>)get(get(decoder,"m_pages"),"m_pages")){
   System.out.println("completed_page");
   for(JPSCommand c:(JPSCommand[])get(page,"m_commands")){
    System.out.print(c.getClass().getSimpleName());
    if(c instanceof JPSPrintableCharacters){String text=((JPSPrintableCharacters)c).getPrintableCharacters();System.out.print(" units=");for(int i=0;i<text.length();i++)System.out.printf("%04x,",(int)text.charAt(i));}System.out.println();
   }
  }
  for(Object command:(List<?>)get(decoder,"m_commands")){
   System.out.print(command.getClass().getSimpleName());
   if(command instanceof JPSPrintableCharacters){String text=((JPSPrintableCharacters)command).getPrintableCharacters();System.out.print(" units=");for(int i=0;i<text.length();i++)System.out.printf("%04x,",(int)text.charAt(i));}
   System.out.println();
  }
  JPSState state=new JPSState("Monospaced",0,false,false,false,false);
  java.awt.image.BufferedImage image=new java.awt.image.BufferedImage(800,200,java.awt.image.BufferedImage.TYPE_INT_RGB);
  java.awt.Graphics2D g=image.createGraphics();state.setImageableArea(800,200);state.setFont(g);state.setPosition(g,0,30);
  for(Object command:(List<?>)get(decoder,"m_commands"))((JPSCommand)command).process(state,g);
  System.out.println("render_x="+state.getX()+" render_y="+state.getY()+" char_advance="+state.getCharAdvance());g.dispose();
  int minX=image.getWidth(),minY=image.getHeight(),maxX=-1,maxY=-1;
  for(int yy=0;yy<image.getHeight();yy++)for(int xx=0;xx<image.getWidth();xx++)if((image.getRGB(xx,yy)&0xFFFFFF)!=0){minX=Math.min(minX,xx);minY=Math.min(minY,yy);maxX=Math.max(maxX,xx);maxY=Math.max(maxY,yy);}
  System.out.println("ink_min_x="+minX+" ink_min_y="+minY+" ink_max_x="+maxX+" ink_max_y="+maxY+" sx="+state.getWidthScale()+" sy="+state.getHeightScale());
  System.exit(0);
 }
}
```
