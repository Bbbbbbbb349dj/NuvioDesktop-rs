import com.lagradost.cloudstream3.plugins.Plugin;
public final class ProbePlugin extends Plugin {
    @Override public void load(android.content.Context context) {
        if (context == null) throw new AssertionError();
        System.setProperty("nuvio.plugin.loaded","yes");
    }
}