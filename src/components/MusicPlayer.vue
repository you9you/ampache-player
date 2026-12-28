<template>
  <el-card v-loading="loading">
    <audio ref="audioElement" preload="auto" :src="audioSrc" @pause="onPause" @play="onPlay" @timeupdate="onTimeupdate"
      @loadedmetadata="(payload) => {
        onLoadedmetadata(payload);
        audioLoading = false;
        if (playStatus) {
          play();
        }
      }" @ended="next">
      {{ t('player.yourBrowserDoesNotSupportTheAudioTag') }}
    </audio>

    <audio style="display: none;" preload="auto" :src="preloadAudio">
      {{ t('player.yourBrowserDoesNotSupportTheAudioTag') }}
    </audio>

    <template #header>
      <div style="text-align: center;">{{ audioTitle }}</div>
    </template>

    <div style="margin: 15px;">
      <img :src="cover == '' ? defaultCover : cover" style="width: 100%" @load="coverLoading = false;" />
    </div>

    <template #footer>
      <el-row justify="space-between">
        <el-col :span="16">

          <el-button-group size="small">
            <el-button @click="last" :disabled="lastDisabled">
              <MediaControl type="last" />
            </el-button>

            <el-button @click="play" v-if="!audio.playing">
              <MediaControl type="play" />
            </el-button>
            <el-button @click="pause" v-if="audio.playing">
              <MediaControl type="pause" />
            </el-button>

            <el-button @click="next" :disabled="nextDisabled">
              <MediaControl type="next" />
            </el-button>

            <el-tooltip placement="top">
              <el-button @click="mute" v-if="!audio.muted">
                <MediaControl type="volumeUp" />
              </el-button>
              <el-button @click="cancelMute" v-if="audio.muted">
                <MediaControl type="volumeOff" />
              </el-button>

              <template #content>
                <el-slider vertical height="100px" style="margin: 15px 0 10px;" :step="0.01" :max="1"
                  v-model="audio.volume" @input="voiceChange()" :format-tooltip="handelVoice" />
              </template>
            </el-tooltip>
          </el-button-group>

        </el-col>
        <el-col :span="6" style="text-align: right;">
          {{ formatSecond(audio.currentTime) }}/{{ formatSecond(audio.maxTime) }}
        </el-col>
      </el-row>
      <el-row>
        <el-slider style="margin-top: 15px;" @input="progressChange()" v-model="audio.currentTime"
          :format-tooltip="formatSecond" :max="audio.maxTime" />
        <div class="audio-item total-time"></div>
      </el-row>
    </template>
  </el-card>

</template>

<script setup lang="ts">
import { ref, toRef, watch } from 'vue';

import defaultCover from '@/assets/cover.webp';
import MediaControl from './MediaControl.vue';

import { useI18n } from 'vue-i18n';
const { t } = useI18n();

const props = defineProps<{
  cover?: string,
  audio: string,
  title: string,
  lastDisabled?: boolean,
  nextDisabled?: boolean,
  preloadAudio?: string,
}>();

const cover = toRef(props, 'cover', defaultCover);
const audioSrc = toRef(props, 'audio');
const audioTitle = toRef(props, 'title');
const lastDisabled = toRef(props, 'lastDisabled', true);
const nextDisabled = toRef(props, 'nextDisabled', true);
const preloadAudio = toRef(props, 'preloadAudio', '');

const loading = ref(true);
const coverLoading = ref(true);
const audioLoading = ref(true);

const playStatus = ref(false);


watch([coverLoading, audioLoading], () => {
  // 图片或音频 任意未加载完成 则 保持加载动画
  loading.value = coverLoading.value || audioLoading.value;
});

watch([audioSrc, cover], () => {
  // 图片或音频 变动时 则 开启加载动画
  coverLoading.value = true;
  audioLoading.value = true;
});


interface Audio {
  // 播放状态
  playing: boolean,
  // 静音状态
  muted: boolean,
  // 音频当前播放时长
  currentTime: number,
  // 音量
  volume: number,
  // 音频最大播放时长
  maxTime: number,
}

const audioElement = ref<any>(null);

const audio = ref<Audio>({
  // 播放状态
  playing: false,
  // 静音状态
  muted: false,
  // 音频当前播放时长
  currentTime: 0,
  // 音量
  volume: 1,
  // 音频最大播放时长
  maxTime: 0,
});
const cacheCurrent = ref(0);
const cacheVoice = ref(1);


// 音频相关方法
const emits = defineEmits<{
  // (e: 'change', value: string[]): void
  (e: 'onPlay'): void;
  (e: 'onPause'): void;
  (e: 'onLast'): void;
  (e: 'onNext'): void;
}>();

// 播放音频
function play() {
  playStatus.value = true;
  audioElement.value.play();
  emits('onPlay');
}

// 暂停音频
function pause() {
  playStatus.value = false;
  audioElement.value.pause();
  emits('onPause');
}

// 上一首
function last() {
  audio.value.currentTime = 0;
  emits('onLast');
}

// 下一首
function next() {
  audio.value.currentTime = 0;
  emits('onNext');
}

// 当音频播放
function onPlay() {
  audio.value.playing = true;
}

// 当音频暂停
function onPause() {
  audio.value.playing = false;
}


// 拖动音量滚动条
function voiceChange() {
  cancelMute(false);
  if (audio.value.volume === 0) {
    mute(false)
  }
  audioElement.value.volume = audio.value.volume;
}

// 静音
function mute(event: any) {
  event && (cacheVoice.value = audio.value.volume);
  audio.value.volume = 0;
  audio.value.muted = true;
  audioElement.value.muted = true;
}
// 取消静音
function cancelMute(event: any) {
  event && (audio.value.volume = cacheVoice.value);
  audio.value.muted = false;
  audioElement.value.muted = false;
}

// 拖动进度滚动条
function progressChange() {
  let value = audio.value.currentTime;

  audioElement.value.currentTime = value >= 0 ? value : cacheCurrent.value;
  // audio.value.currentTime = value >= 0 ? value : cacheCurrent.value
}

// 当timeupdate事件大概每秒一次，用来更新音频流的当前播放时间
function onTimeupdate(res: any) {
  audio.value.currentTime = res.target.currentTime
}

// 获取音频长度
function onLoadedmetadata(res: any) {
  audio.value.maxTime = parseInt(res.target.duration)
}

// 处理音量显示
function handelVoice() {
  return Number(audio.value.volume.toFixed(2)) * 100;
}

// 将整数转化成时分秒
function formatSecond(value: string | number | undefined) {

  let secondType = typeof value;

  if (secondType === 'number' || secondType === 'string') {
    let second = parseInt(value as string);

    cacheCurrent.value = second;

    let hours = Math.floor(second / 3600);
    second = second - hours * 3600;
    let mimute = Math.floor(second / 60);
    second = second - mimute * 60;

    return ('0' + mimute).slice(-2) + ':' + ('0' + second).slice(-2);
  } else {
    return '00:00';
  }
}

</script>
