# The JNI bridge calls these by name (engine/jni/tipiti_jni.cpp).
-keep class com.margelo.nitro.app.tipiti.EngineJni { *; }
-keep interface com.margelo.nitro.app.tipiti.EngineJni$Listener { *; }
-keep class * implements com.margelo.nitro.app.tipiti.EngineJni$Listener {
  public void onProgress(long, long, int, int);
  public boolean shouldAbort();
}
