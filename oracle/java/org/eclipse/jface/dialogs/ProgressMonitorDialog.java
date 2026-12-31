package org.eclipse.jface.dialogs;
import org.eclipse.jface.operation.IRunnableWithProgress;
import org.eclipse.swt.widgets.Shell;
/** Runs the operation on the calling thread, so tools finish deterministically without a window. */
public class ProgressMonitorDialog {
    public ProgressMonitorDialog(Shell s) {}
    public void run(boolean fork, boolean cancelable, IRunnableWithProgress r) throws java.lang.reflect.InvocationTargetException, InterruptedException {
        r.run(new org.eclipse.core.runtime.NullProgressMonitor());
    }
}
