import 'element-plus/theme-chalk/el-message-box.css';
import { ElMessageBox } from 'element-plus';

export const onError = (error: Error | string) => {
    console.error(error);

    return ElMessageBox.alert((error as Error).message || error as string, 'Error', {
        // if you want to disable its autofocus
        // autofocus: false,
        confirmButtonText: 'OK',
    });
};