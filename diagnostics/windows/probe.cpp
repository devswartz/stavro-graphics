// Win32 owns the window, lifetime and log. Graphics uses only the public DLL ABI.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stavro_native.h>
#include <cstdio>
#include <string>

static HANDLE output;
static void logLine(const char* line){
    DWORD written;
    WriteFile(output,line,static_cast<DWORD>(strlen(line)),&written,nullptr);
    WriteFile(output,"\r\n",2,&written,nullptr);
}
static int report(const char* stage,int value){
    char line[256];
    std::snprintf(line,sizeof line,"[Host] %s = %d",stage,value);
    logLine(line);
    return value;
}
static bool draw(SGContext id, HWND window, bool check){
    if(report("sg_native_target",sg_native_target(id,4,480,300,0,reinterpret_cast<uintptr_t>(window))))return false;
    const auto adapter=sg_native_adapter(id);
    if(!adapter)return false;
    logLine(adapter);
    auto kind=report("sg_native_kind",sg_native_kind(id));
    logLine(kind==4?"Software adapter":kind==3?"Virtual adapter":
            (kind==1||kind==2)?"Hardware adapter":"Unclassified adapter");
    if(report("sg_begin",sg_begin(id,480,300))||
       report("background",sg_rect(id,0,0,480,300,0x132437ff))||
       report("sg_begin_layer",sg_begin_layer(id,1,4,4,0))||
       report("source",sg_rect(id,0,0,4,4,0x25d4b5ff))||
       report("sg_end_layer",sg_end_layer(id))||
       report("sg_set_clip",sg_set_clip(id,0,0,480,300))||
       report("triangle 1",sg_triangle(id,1,90,60,0,0,255,255,390,60,4,0,255,255,90,240,0,4,255,255))||
       report("triangle 2",sg_triangle(id,1,90,240,0,4,255,255,390,60,4,0,255,255,390,240,4,4,255,255)))return false;
    int rc=report("sg_finish (1 = native mesh, 0 = CPU)",sg_finish(id,SG_RETAINED));
    if(rc!=1){logLine("Native mesh unavailable. No CPU image presented.");return false;}
    if(report("mesh vertices",sg_surface_stat(id,16))!=6)return false;
    if(check){
        if(report("sg_surface_capture",sg_surface_capture(id)))return false;
        auto pixels=sg_output(id);
        if(!pixels||sg_length(id)!=480*300*4)return false;
        auto matches=[&](int x,int y,int r,int g,int b){
            auto p=pixels+(y*480+x)*4;
            return abs(p[0]-r)<=1&&abs(p[1]-g)<=1&&abs(p[2]-b)<=1&&p[3]==255;
        };
        if(!matches(20,20,19,36,55)||!matches(150,100,37,212,181)||!matches(330,200,37,212,181))return false;
        logLine("Pixel checks passed");
    }
    return report("sg_native_present",sg_native_present(id))==0;
}
int WINAPI wWinMain(HINSTANCE instance,HINSTANCE,PWSTR args,int){
    bool check=wcscmp(args,L"--check")==0;
    wchar_t path[32768];
    auto length=GetModuleFileNameW(nullptr,path,32768);
    if(!length||length>=32768)return 1;
    auto folder=std::wstring(path,length);
    folder.resize(folder.find_last_of(L"\\/")+1);
    auto file=folder+L"Log.txt";
    output=CreateFileW(file.c_str(),GENERIC_WRITE,FILE_SHARE_READ,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);
    if(output==INVALID_HANDLE_VALUE && GetLastError()==ERROR_FILE_EXISTS){
        file=folder+L"Log-"+std::to_wstring(GetTickCount64())+L".txt";
        output=CreateFileW(file.c_str(),GENERIC_WRITE,FILE_SHARE_READ,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);
    }
    if(output==INVALID_HANDLE_VALUE||!SetStdHandle(STD_ERROR_HANDLE,output)){
        if(!check)MessageBoxW(nullptr,L"Please extract the ZIP into a writable folder and try again.",L"Cannot create diagnostic log",MB_OK);
        return 2;
    }
    logLine("Stavro Graphics M11.55.W01 | Windows x64 DX12");
    logLine(sg_version());logLine(sg_commit());
    DWORD style=WS_OVERLAPPED|WS_CAPTION|WS_SYSMENU;
    RECT rect{0,0,480,300};AdjustWindowRect(&rect,style,FALSE);
    WNDCLASSW wc{};wc.lpfnWndProc=DefWindowProcW;wc.hInstance=instance;wc.lpszClassName=L"StavroDxProbe";
    RegisterClassW(&wc);
    HWND window=CreateWindowW(wc.lpszClassName,L"Stavro Graphics | DX12",style,CW_USEDEFAULT,CW_USEDEFAULT,
                              rect.right-rect.left,rect.bottom-rect.top,nullptr,nullptr,instance,nullptr);
    if(!window)report("CreateWindow error",GetLastError());
    else {ShowWindow(window,SW_SHOW);UpdateWindow(window);}
    SGContext id=sg_create(1);
    report("sg_create",id);
    bool ok=window&&id&&draw(id,window,check);
    logLine(ok?"Native mesh submitted and presented":"Probe failed. Review the preceding stage.");
    FlushFileBuffers(output);
    if(!check){
        if(ok){
            ULONGLONG until=GetTickCount64()+3000;
            MSG msg{};
            while(GetTickCount64()<until){
                while(PeekMessageW(&msg,nullptr,0,0,PM_REMOVE)){
                    if(msg.message==WM_CLOSE||msg.message==WM_QUIT){until=0;break;}
                    TranslateMessage(&msg);DispatchMessageW(&msg);
                }
                Sleep(10);
            }
        }
    }
    if(id){
        report("sg_surface_target detach",sg_surface_target(id,0,0,0));
        report("sg_destroy",sg_destroy(id));
    }
    if(window)DestroyWindow(window);
    FlushFileBuffers(output);
    if(!check)MessageBoxW(nullptr,file.c_str(),ok?L"DX12 rectangle presented. Log saved":L"DX12 check failed. Log saved",MB_OK);
    return ok?0:3;
}
