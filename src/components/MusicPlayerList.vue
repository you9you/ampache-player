<style scoped>
.el-card__body {
  padding-top: 0;
}

div.music-item {
  cursor: pointer;
  margin: 0;
  padding: 16px 10px;
}

div.music-item p {
  margin: 0;
}

div.music-item:hover {
  background: #FAFAFA;
}

div.music-item.active {
  background: #F0F2F5;
}

div.music-item+div.music-item {
  border-top: 1px outset #EBEEF5;
}

p.artist {
  /* float: right; */
  color: #909399;
}

.el-image {
  border-radius: 10px;
}
</style>
<template>
  <el-card>

    <template #header>
      <el-tag style="float: right;" type="info">{{ musicList.length }}</el-tag>
      <div style="clear: both;"></div>
    </template>

    <el-empty v-if="musicList.length == 0" :description="t('player.noAvailableMusic')" />


    <el-scrollbar v-else :height="height" style="padding-right: 15px;" ref="scrollbarRef">
      <el-row v-for="(music, index) in musicList" :class="{ 'music-item': true, active: current == music.id }"
        :id="`music-item-${music.id}`" @click="emits('click', music.id, index)">

        <!-- 封面 -->
        <el-col :span="4">
          <el-image fit="cover" :key="music.cover" :src="music.cover" lazy>
            <template #error>
              <el-image fit="cover" :key="music.cover" :src="defaultCover" lazy />
            </template>
          </el-image>
        </el-col>

        <!-- 标题 / 作者 -->
        <el-col :span="20" style="padding: 15px;">
          <p>{{ music.title }}</p>
          <p class="artist">{{ music.artist }}</p>
        </el-col>
      </el-row>
    </el-scrollbar>

  </el-card>

</template>

<script setup lang="ts">
import { ref, toRef, watch } from 'vue';
import { type Music } from '@/types';
import { type ElScrollbar } from 'element-plus';
import defaultCover from '@/assets/cover.webp';

import { useI18n } from 'vue-i18n';
const { t } = useI18n();

const props = defineProps<{
  musicList?: Music[],
  current?: string,
  height?: string | number,
  // audio: string,
  // title: string,
}>();

const scrollbarRef = ref<InstanceType<typeof ElScrollbar>>();

const musicList = toRef(props, 'musicList', []);
const current = toRef(props, 'current', '-1');

const height = toRef(props, 'height', '400px');

watch(current, function () {
  // scrollbarRef.value!.setScrollTop((document.querySelector(`#music-item-${current.value}`) as HTMLElement).offsetTop);

  // BUG: 无滚动动画
  scrollbarRef.value!.scrollTo({
    top: (document.querySelector(`#music-item-${current.value}`) as HTMLElement).offsetTop,
    behavior: 'smooth',
  });
});

// 列表相关方法
const emits = defineEmits<{
  // (e: 'change', value: string[]): void

  // 播放触发
  (e: 'click', id: string, index: number): void;
}>();



</script>
