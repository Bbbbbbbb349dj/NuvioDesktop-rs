import com.google.gson.*;
import nuvio.Engine;
import javax.swing.*;
import java.awt.*;
import java.nio.file.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
import java.net.URI;
import java.util.*;

public class Check {
 static final String SHA="80a747f8584cc6a75ffa2143d8b2b4169daca98907cfa1b1935665d3321ad81b";
 static final String REPO="https://raw.githubusercontent.com/phisher98/cloudstream-extensions-phisher/refs/heads/builds/repo.json";
 static JsonObject obj(String s){return JsonParser.parseString(s).getAsJsonObject();}
 static JsonArray arr(String s){return JsonParser.parseString(s).getAsJsonArray();}
 static void run(Consumer<String> log) throws Throwable {
    var entries=arr(Engine.catalog(REPO));
    log.accept("Phisher Repo entries: "+entries.size());
    String url=null;
    for(var item:entries){
       var row=item.getAsJsonObject();
       if("StreamPlay".equals(row.get("name").getAsString())) url=row.get("url").getAsString();
    }
    if(url==null || !"raw.githubusercontent.com".equals(URI.create(url).getHost())) throw new Exception("StreamPlay missing");
    Path folder=Files.createTempDirectory("streamplay-check");
    folder.toFile().deleteOnExit();
    String digest=Engine.stage(url,folder.toString());
    Path file=folder.resolve(digest+".cs3");
    file.toFile().deleteOnExit();
    if(!digest.equals(SHA)) throw new Exception("Published plugin changed. Stopped before execution.");
    log.accept("StreamPlay 780 package verified. Converting Android bytecode...");
    log.accept("Registered: "+Engine.activate(file.toString(),digest));
    var providers=obj(Engine.listProviders());
    String id=null;
    for(var e:providers.entrySet()) if(e.getValue().getAsString().equalsIgnoreCase("StreamPlay")) id=e.getKey();
    if(id==null) throw new Exception("No StreamPlay provider");
    String query="A Trip to the Moon";
    var results=arr(Engine.search(id,query));
    log.accept("Search results: "+results.size());
    for(var item:results){
        var row=item.getAsJsonObject();
        if(!query.equalsIgnoreCase(row.get("name").getAsString())) continue;
        var details=obj(Engine.details(id,row.get("url").getAsString()));
        if(!details.has("year") || details.get("year").getAsInt()!=1902) continue;
        log.accept("Matched A Trip to the Moon (1902). Requesting sources...");
        var data=details.getAsJsonArray("videos").get(0).getAsJsonObject().get("data").getAsString();
        var sources=obj(Engine.sources(id,data)).getAsJsonArray("links");
        log.accept("StreamPlay returned "+sources.size()+" source(s).");
        int tried=0;
        for(var src:sources){
            var link=src.getAsJsonObject();
            String media=link.get("url").getAsString();
            if(!media.startsWith("https://") || tried>=3) continue;
            tried++;
            if(!Files.exists(Path.of("decode.exe"))) {log.accept("Decoder unavailable");return;}
            var args=new ArrayList<>(java.util.List.of("decode.exe","-nostdin","-v","error","-protocol_whitelist","https,tls,tcp,crypto","-rw_timeout","10000000"));
            if(link.has("referer") && !link.get("referer").getAsString().isBlank()){
                args.add("-referer"); args.add(link.get("referer").getAsString().replaceAll("[\\r\\n]",""));
            }
            args.addAll(java.util.List.of("-i",media,"-map","0:v:0","-an","-frames:v","30","-f","framemd5","-"));
            Path report=Files.createTempFile("frames",".txt");
            try {
                var p=new ProcessBuilder(args).redirectOutput(report.toFile()).redirectError(ProcessBuilder.Redirect.DISCARD).start();
                if(!p.waitFor(25,TimeUnit.SECONDS)){p.destroyForcibly().waitFor();continue;}
                try(var lines=Files.lines(report)){
                    if(lines.filter(s->s.startsWith("0,")).count()>=30){log.accept("PASS: decoded 30 video frames from source "+tried);return;}
                }
            } finally { Files.deleteIfExists(report); }
        }
        log.accept("No verified decode from "+tried+" HTTPS candidates.");return;
    }
    log.accept("No exact 1902 match. No playback attempted.");
 }
 public static void main(String[] args){
    boolean ci=args.length>0;
    JTextArea area=new JTextArea(18,62);
    area.setEditable(false);area.setLineWrap(true);area.setWrapStyleWord(true);area.setMargin(new Insets(15,15,15,15));
    if(!ci){
        if(JOptionPane.showConfirmDialog(null,"Download and run third-party StreamPlay 780 in this process?\nThis test contacts external providers and is not sandboxed.","Nuvio compatibility test",JOptionPane.OK_CANCEL_OPTION)!=JOptionPane.OK_OPTION) System.exit(0);
        JFrame f=new JFrame("Nuvio | StreamPlay compatibility test");
        f.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);f.add(new JScrollPane(area));f.pack();f.setLocationRelativeTo(null);f.setVisible(true);
    }
    Consumer<String> log=s->{if(ci) System.out.println("CHECK "+s); else SwingUtilities.invokeLater(()->area.append(s+"\n"));};
    try {run(log);} catch(Throwable t){
        for(int i=0;i<5 && t!=null;i++,t=t.getCause())
            log.accept(t.getClass().getSimpleName()+": "+String.valueOf(t.getMessage()).replaceAll("https?://\\S+","[URL]"));
    }
    log.accept("Test finished.");
    if(ci) System.exit(0);
 }
}