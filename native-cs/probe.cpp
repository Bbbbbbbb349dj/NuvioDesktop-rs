#include <windows.h>
#include <jni.h>
#include <iostream>
#include <filesystem>
int main() {
    namespace fs = std::filesystem;
    auto bin = fs::absolute("runtime/bin");
    SetDllDirectoryW(bin.c_str());
    auto dll = LoadLibraryW((bin/"server/jvm.dll").c_str());
    if (!dll) { std::cerr << "JVM load error " << GetLastError(); return 1; }
    auto create = reinterpret_cast<decltype(&JNI_CreateJavaVM)>(GetProcAddress(dll,"JNI_CreateJavaVM"));
    if (!create) return 2;
    std::string path = "-Djava.class.path=.";
    for (auto &file : fs::directory_iterator("lib"))
        if(file.path().extension()==".jar") path += ";" + file.path().string();
    JavaVMOption option{path.data(),nullptr};
    JavaVMInitArgs args{JNI_VERSION_1_8,1,&option,JNI_FALSE};
    JavaVM *vm=nullptr;
    JNIEnv *env=nullptr;
    if(create(&vm,reinterpret_cast<void**>(&env),&args)!=JNI_OK) return 3;
    auto cls=env->FindClass("Embedded");
    auto method=cls ? env->GetStaticMethodID(cls,"verify","()V") : nullptr;
    if(method) env->CallStaticVoidMethod(cls,method);
    bool failed=!method || env->ExceptionCheck();
    if(failed) env->ExceptionDescribe();
    vm->DestroyJavaVM();
    return failed ? 4 : 0;
}