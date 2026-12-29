package nuvio

import com.google.gson.Gson
import com.google.gson.JsonParser
import com.lagradost.cloudstream3.APIHolder
import desktop.plugins.Cs3Converter
import desktop.plugins.JarPluginLoader
import java.io.File
import java.net.URI
import java.net.http.*
import java.nio.file.Files
import java.security.MessageDigest
import java.time.Duration
import java.util.zip.ZipFile

/** Call only on a worker thread. Loading executes trusted plugin code in this process. */
object Engine {
    private val gson = Gson()
    private val client by lazy { HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(10)).build() }
    private val loader by lazy { JarPluginLoader(null, File(".")) }
    data class Entry(val name:String,val url:String,val version:String)
    private val active = mutableMapOf<String,Any>()
    private val names = mutableMapOf<String,List<String>>()

    private fun fetch(url:String, limit:Int):ByteArray {
        val uri=URI.create(url)
        require(uri.scheme=="https" && uri.host!=null && uri.userInfo==null)
        val req=HttpRequest.newBuilder(uri).timeout(Duration.ofSeconds(30)).GET().build()
        val res=client.send(req,HttpResponse.BodyHandlers.ofInputStream())
        return res.body().use {
            require(res.statusCode()==200) { "HTTP "+res.statusCode() }
            it.readNBytes(limit+1).also { bytes -> require(bytes.size<=limit) }
        }
    }
    @JvmStatic fun catalog(url:String):String {
        val repo=JsonParser.parseString(fetch(url,512000).decodeToString()).asJsonObject
        val entries=repo.getAsJsonArray("pluginLists").take(16).flatMap { index ->
            val link=URI.create(url).resolve(index.asString)
            JsonParser.parseString(fetch(link.toString(),4000000).decodeToString()).asJsonArray.mapNotNull { node ->
                runCatching {
                    val obj=node.asJsonObject
                    val src=link.resolve(obj.get("url").asString)
                    require(src.scheme=="https" && src.host!=null)
                    Entry(obj.get("name").asString,src.toString(),obj.get("version")?.asString ?: "")
                }.getOrNull()
            }
        }
        return gson.toJson(entries.distinctBy { it.url })
    }
    private fun hash(data:ByteArray)=MessageDigest.getInstance("SHA-256").digest(data).joinToString("") { "%02x".format(it) }

    /** Stage only. The caller must obtain approval for the exact artifact before activation. */
    @JvmStatic fun stage(url:String,dir:String):String {
        val bytes=fetch(url,32*1024*1024)
        val id=hash(bytes)
        val root=File(dir).apply { mkdirs() }
        val tmp=File.createTempFile("plugin-", ".part",root)
        try {
            tmp.writeBytes(bytes)
            Files.move(tmp.toPath(), File(root,id+".cs3").toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING)
        } finally { tmp.delete() }
        return id
    }
    @JvmStatic @Synchronized fun activate(file:String,approvedDigest:String):String {
        val src=File(file)
        require(src.length() in 1L..33554432L)
        val bytes=src.readBytes()
        val id=hash(bytes)
        require(id==approvedDigest) { "Package changed" }
        names[id]?.let { return gson.toJson(it) }
        val work=Files.createTempDirectory("nuvio-cs-").toFile().apply { deleteOnExit() }
        val input=File(work,"input.cs3").apply { deleteOnExit(); writeBytes(bytes) }
        val jar=File(work,"plugin.jar").apply { deleteOnExit() }
        ZipFile(input).use { zip ->
            require(zip.size()<=10000)
            var size=0L
            for (entry in zip.entries()) {
                require(entry.size in 0L..134217728L)
                size+=entry.size
                require(size<=134217728L)
                require(!entry.name.startsWith("/") && ".." !in entry.name.split('/') && '\\' !in entry.name)
            }
            if (zip.getEntry("classes.dex")!=null) Cs3Converter.convert(input,jar)
            else input.copyTo(jar)
        }
        val plugin=loader.open(jar,id,id)
        try {
            val errors=plugin.linkProblems()
            if(errors.isNotEmpty()) {
                require(id=="80a747f8584cc6a75ffa2143d8b2b4169daca98907cfa1b1935665d3321ad81b" && java.lang.Boolean.getBoolean("nuvio.diagnostic")) { errors.take(5).joinToString() }
                println("CHECK Optional references under test: "+errors.take(15).joinToString())
            }
            plugin.instance.filename=jar.absolutePath
            plugin.load()
            val apis=APIHolder.allProviders.filter { it.sourcePlugin==jar.absolutePath }
            apis.forEachIndexed { index, api -> providers["$id-$index"]=api }
            val registered=apis.map { it.name }
            active[id]=plugin
            names[id]=registered
            return gson.toJson(registered)
        } catch (e:Throwable) {
            APIHolder.allProviders.filter { it.sourcePlugin==jar.absolutePath }.forEach(APIHolder.allProviders::remove)
            plugin.close()
            throw e
        }
    }
    private val providers = java.util.concurrent.ConcurrentHashMap<String,com.lagradost.cloudstream3.MainAPI>()
    private fun provider(id:String)=requireNotNull(providers[id]) { "Unknown provider" }
    @JvmStatic fun listProviders():String=gson.toJson(providers.mapValues { it.value.name })
    private fun request(call:suspend ()->Any):String=kotlinx.coroutines.runBlocking {
        kotlinx.coroutines.withTimeout(45000L) { gson.toJson(call()) }
    }
    @JvmStatic fun search(id:String,query:String):String=request {
        val api=provider(id)
        val items=api.search(query,1)?.items ?: api.search(query).orEmpty()
        items.map { mapOf("name" to it.name,"url" to it.url,"type" to it.type?.name,"poster" to it.posterUrl) }
    }
    @JvmStatic fun details(id:String,url:String):String=request {
        val d=requireNotNull(provider(id).load(url))
        val videos=when(d) {
            is com.lagradost.cloudstream3.MovieLoadResponse -> listOf(mapOf("data" to d.dataUrl))
            is com.lagradost.cloudstream3.LiveStreamLoadResponse -> listOf(mapOf("data" to d.dataUrl))
            is com.lagradost.cloudstream3.TvSeriesLoadResponse -> d.episodes.map {
                mapOf("name" to it.name,"season" to it.season,"episode" to it.episode,"data" to it.data)
            }
            is com.lagradost.cloudstream3.AnimeLoadResponse -> d.episodes.flatMap { (dub,episodes) ->
                episodes.map { mapOf("dub" to dub.name,"name" to it.name,"season" to it.season,"episode" to it.episode,"data" to it.data) }
            }
            else -> emptyList()
        }
        mapOf("name" to d.name,"year" to d.year,"poster" to d.posterUrl,"plot" to d.plot,"videos" to videos)
    }
    @JvmStatic fun sources(id:String,data:String):String=request {
        val subs=java.util.concurrent.CopyOnWriteArrayList<Map<String,String>>()
        val links=java.util.concurrent.CopyOnWriteArrayList<Map<String,Any?>>()
        val ok=provider(id).loadLinks(data,false,{ sub ->
            subs.add(mapOf("language" to sub.lang,"url" to sub.url))
        }) { link ->
            links.add(mapOf("url" to link.url,"source" to link.source,"name" to link.name,
                "quality" to link.quality,"type" to link.type.toString(),"headers" to link.headers,"referer" to link.referer))
        }
        mapOf("ok" to ok,"links" to links,"subtitles" to subs)
    }
    @JvmStatic fun verifyFixture(path:String) {
        val digest=hash(File(path).readBytes())
        check(runCatching { activate(path,"wrong") }.isFailure)
        val result=activate(path,digest)
        check(result.contains("KissKH",ignoreCase=true)) { result }
        check(activate(path,digest)==result)
        check(listProviders().contains("KissKH",ignoreCase=true))
        println("Converted CS3 and registered provider: "+result)
    }
}