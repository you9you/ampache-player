<template>
    <div v-title="title"></div>

    <el-row :gutter="layoutSize.gutter">
        <el-col :xs="layoutSize.xs" :sm="layoutSize.sm" :md="layoutSize.md" :lg="layoutSize.lg" :xl="layoutSize.xl">
            <MusicPlayer style="margin: auto;max-width: 480px;" :audio="audio" :preload-audio="preloadAudio"
                :title="title" :cover="cover" @on-last="onLast" @on-next="onNext" :last-disabled="!canLast()"
                :next-disabled="!canNext()" />
        </el-col>

        <el-col :xs="layoutSize.xs" :sm="layoutSize.sm" :md="layoutSize.md" :lg="layoutSize.lg" :xl="layoutSize.xl">

            <MusicPlayerList :music-list="musicList" :current="id"
                @click="(id, index) => { currentMusic = index; generateRandomPlayerList(index); }" />
        </el-col>

    </el-row>

</template>

<script setup lang="ts">
import { ref, nextTick, watch } from 'vue';
import MusicPlayer from '@/components/MusicPlayer.vue';
import MusicPlayerList from '@/components/MusicPlayerList.vue';
import { layoutSize, musicList, randomMusicIndexList } from '@/public';
import { setting } from '@/components/AppSetting';


const id = ref<string | undefined>(undefined);
const cover = ref<string | undefined>(undefined);
const audio = ref<string>('');
const preloadAudio = ref<string>('');
const title = ref<string>('');

const currentMusic = ref<number>(-1);


// 生成随机数
function getRandomInt(min: number, max: number): number {
    min = Math.ceil(min);
    max = Math.floor(max);
    return Math.floor(Math.random() * (max - min + 1)) + min;
}


// 随机播放列表生成
// TODO: randomMusicIndexList->public.ts?

function generateRandomPlayerList(firstMusic?: number) {
    // 设置firstMusic字段，将清空随机列表并将firstMusic放置在随机列表的第一个
    if (firstMusic != undefined) {
        randomMusicIndexList.value = [];
    }

    // 开启随机 且 (列表为空 或 最后一首)
    if (setting.value.randomizer && (randomMusicIndexList.value.length == 0 || currentMusic.value == randomMusicIndexList.value.length - 1)) {
        // 从 musicList 循环 并随机插入
        randomMusicIndexList.value = [];
        for (let i = 0; i < musicList.value.length; i++) {
            randomMusicIndexList.value.splice(getRandomInt(0, randomMusicIndexList.value.length), 0, i);
        }

        // 列表不未空 默认选择第一首
        if (musicList.value.length > 0) {
            nextTick(() => {
                // 当前选中音乐
                currentMusic.value = 0;
            });
        }
    }

    // 设置为当前第一首
    if (firstMusic != undefined) {
        randomMusicIndexList.value = randomMusicIndexList.value.filter(function (item) {
            return item != firstMusic;
        });

        randomMusicIndexList.value.splice(0, 0, firstMusic);
    }
}

// 随机播放列表
generateRandomPlayerList();
watch(currentMusic, () => {
    generateRandomPlayerList();
});

// 监听当前音乐 进行切换
watch(currentMusic, () => {
    nextTick(() => {
        // 选择音乐/上一首/下一首

        // random list
        let music;
        let nextMusic;
        if (setting.value.randomizer) {
            music = musicList.value[randomMusicIndexList.value[currentMusic.value]];
            nextMusic = canNext() ? musicList.value[randomMusicIndexList.value[currentMusic.value + 1]].src : '';
        } else {
            music = musicList.value[currentMusic.value];
            nextMusic = canNext() ? musicList.value[currentMusic.value + 1].src : '';
        }

        id.value = music.id;
        audio.value = music.src;
        title.value = music.title;
        cover.value = music.cover;

        preloadAudio.value = nextMusic;
    });
});


if (musicList.value.length > 0) {
    // 当前选中音乐
    currentMusic.value = 0;
    // nextTick(() => {
    //     changeMusic();
    // });
}


function onLast() {
    //上一首
    if (canLast()) {
        currentMusic.value -= 1;
    }
}

function onNext() {
    //下一首
    if (canNext()) {
        currentMusic.value += 1;
    }
}

function canLast() {
    //允许上一首
    return currentMusic.value > 0
}

function canNext() {
    //允许下一首
    return currentMusic.value + 1 < musicList.value.length
}

</script>