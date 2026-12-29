import desktop.plugins.JarPluginLoader;
import java.io.File;
public final class Embedded {
    public static void verify() throws Throwable {
        nuvio.Engine.verifyFixture("KissKH.cs3");
        var loader = new JarPluginLoader(null,new File("."));
        var plugin = loader.open(new File("probe.jar"),"probe","Contract test");
        try {
            plugin.load();
            if (!"yes".equals(System.getProperty("nuvio.plugin.loaded")))
                throw new AssertionError("Callback missing");
            System.out.println("CloudStream plugin loaded in process");
        } finally { plugin.close(); }
    }
}