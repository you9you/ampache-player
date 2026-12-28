<style scoped>
.el-menu {
  height: 100vh;
  float: left;
  overflow-y: auto;
}

.el-menu:not(.el-menu--collapse) {
  width: 200px;
  min-height: 400px;
}

.el-row {
  margin-left: 0;
  margin-right: 0;
}
</style>
<template>

  <el-menu :default-active="router.currentRoute.value.fullPath" :router="true" :collapse="isCollapse">
    <el-menu-item @click="isCollapse = !isCollapse">
      <el-icon>
        <icon-menu v-if="!isCollapse" />
        <More v-else />
      </el-icon>
      <template #title>{{ t('expand/collapse') }}</template>
    </el-menu-item>

    <el-divider />

    <el-menu-item index="/">
      <el-icon>
        <VideoPlay />
      </el-icon>
      <template #title>{{ t('player.label') }}</template>
    </el-menu-item>
    <el-menu-item index="/setting">
      <el-icon>
        <icon-setting />
      </el-icon>
      <template #title>{{ t('setting.label') }}</template>
    </el-menu-item>
    <el-menu-item index="/about">
      <el-icon>
        <Warning />
      </el-icon>
      <template #title>{{ t('about.label') }}</template>
    </el-menu-item>
  </el-menu>

  <!-- 路由出口 -->
  <!-- 路由匹配到的组件将渲染在这里 -->
  <el-row>
    <el-col style="padding: 15px;">
      <router-view v-if="!loading"></router-view>
      <div v-else v-loading="true" style="min-height: 60vh;"></div>
    </el-col>
  </el-row>

</template>

<script lang="ts" setup>
import { onError } from '@/components/ErrorMessageBox';
import 'element-plus/theme-chalk/el-notification.css';
import { ElNotification } from 'element-plus';
import { useRouter } from 'vue-router';
import { ref, provide } from 'vue';
import {
  Menu as IconMenu,
  More,
  Setting as IconSetting,
  Warning,
  VideoPlay,
} from '@element-plus/icons-vue';
import { listen } from '@tauri-apps/api/event';
import { setting, readSetting } from '@/components/AppSetting';
import ampache from '@/components/ampache/v6';
import { musicList } from '@/public';
import { AmpacheAuthType } from '@/types';

import { useI18n } from 'vue-i18n';
import { loadLanguage } from './i18n';
const { locale, t } = useI18n();

const router = useRouter();
const isCollapse = ref(true);
const loading = ref(true);


const client = new ampache();
provide('client', client);

async function loadSongs() {
  //TODO: 分批获取: client.info.songs
  let data = await client.songs();

  let localMusicList = [];
  for (let music of data.song) {
    localMusicList.push({
      id: music.id,
      title: music.title,
      src: music.url,
      artist: music.artist.name,
      cover: music.art,
    });
  }
  // localMusicList耗时0

  musicList.value = localMusicList;

  ElNotification({
    title: t('loadedSize', { size: musicList.value.length }),
    message: t('loadedSuccessfully'),
    type: 'success',
  });
}

provide('reloadSongs', loadSongs);

listen<string>('destroyed', (event) => {
  console.log(client.goodbye());
}).catch(function (error) { });

// 加载设置
readSetting().then(function () {
  client.setURL(setting.value.ampacheURL);

  let handshake;
  switch (setting.value.ampacheAuthType) {
    case AmpacheAuthType.UserWithPassword:
      handshake = client.handshake_password(setting.value.ampacheUsername, setting.value.ampachePassword);
      break;
    case AmpacheAuthType.UserWithApiKey:
      handshake = client.handshake_apikey(setting.value.ampacheUsername, setting.value.ampacheApiKey);
      break;
    default:
      handshake = new Promise(() => {
        throw new Error(t('unsupportedAuthenticationType'));
      });
      break;
  }

  handshake.then(function (data) {
    loadSongs().then(function () {
      loading.value = false;
    }).catch(appOnError);
  }).catch(appOnError);
}).catch(appOnError).finally(function () {
  // 加载语言
  // locale.value = setting.value.language || 'en';
  loadLanguage(setting.value.language);
});

function appOnError(error: string | Error) {
  loading.value = false;
  onError(error);
}

</script>
