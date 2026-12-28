import { ref } from 'vue';
import { join } from '@tauri-apps/api/path';
import { BaseDirectory, readTextFile, writeTextFile, exists, mkdir } from '@tauri-apps/plugin-fs';
import { AmpacheAuthType, type Setting } from '@/types';

/*
Tauri 2 的文件访问权限配置在 src-tauri/capabilities/default.json：
- 命令权限：`fs:default`（读 + 创建应用目录）+ `fs:allow-write-text-file`（写）
- 路径范围：`fs:scope` 放行 `$APPCONFIG/**`

BaseDirectory 对应的可用变量：$APPCONFIG, $APPDATA, $APPLOCALDATA, $APPCACHE,
$APPLOG, $AUDIO, $CACHE, $CONFIG, $DATA, $LOCALDATA, $DESKTOP, $DOCUMENT,
$DOWNLOAD, $EXE, $FONT, $HOME, $PICTURE, $PUBLIC, $RUNTIME, $TEMPLATE,
$VIDEO, $RESOURCE, $APP, $LOG, $TEMP。

注意 v1 -> v2 的 API 变化：
- `createDir` 改名 `mkdir`
- 选项键 `dir` 改名 `baseDir`
- `writeTextFile({ path, contents }, opts)` 改为 `writeTextFile(path, data, opts)`
*/

const dir = BaseDirectory.AppConfig;

export const setting = ref<Setting>({
  language: '',
  ampacheURL: '',
  ampacheAuthType: AmpacheAuthType.UserWithPassword,
  ampacheUsername: '',
  ampachePassword: '',
  ampacheApiKey: '',

  randomizer: false,
});

readSetting().catch(function (error) {
  console.error(error);
});

export async function readSetting() {
  let filePath = await join('data', 'setting.json');
  setting.value = JSON.parse(await readTextFile(filePath, { baseDir: dir }));
}

export async function writeSetting() {
  if (!await exists('data', { baseDir: dir })) {
    await mkdir('data', { baseDir: dir, recursive: true });
  }
  let filePath = await join('data', 'setting.json');
  await writeTextFile(filePath, JSON.stringify(setting.value), { baseDir: dir });
}