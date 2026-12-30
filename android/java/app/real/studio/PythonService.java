package app.real.studio;

import android.app.Service;
import android.content.Intent;
import android.os.*;

public final class PythonService extends Service {
    private final Handler clock=new Handler(Looper.getMainLooper());
    private final Binder endpoint=new Binder(){
        @Override protected synchronized boolean onTransact(int code,Parcel in,Parcel out,int flags) throws RemoteException {
            if(code!=IBinder.FIRST_CALL_TRANSACTION) return super.onTransact(code,in,out,flags);
            in.enforceInterface("app.real.studio.Python");
            if(Binder.getCallingUid()!=android.os.Process.myUid()) throw new SecurityException();
            String folder=in.readString();
            Runnable timeout=()->android.os.Process.killProcess(android.os.Process.myPid());
            clock.postDelayed(timeout,85000);
            try {
                boolean ok=Core.interpret(folder);
                out.writeNoException();
                out.writeInt(ok?1:0);
                return true;
            } finally { clock.removeCallbacks(timeout); }
        }
    };
    @Override public IBinder onBind(Intent intent){return endpoint;}
}
