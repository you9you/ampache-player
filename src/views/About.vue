<style scoped>
.el-card {
    margin: auto;
    max-width: 480px;
}

.el-tag+.el-tag {
    margin-top: 2px;
    margin-left: 5px;
}
</style>

<template>
    <div v-title="t('about.label')"></div>

    <el-row :gutter="layoutSize.gutter">
        <el-col :xs="layoutSize.xs" :sm="layoutSize.sm" :md="layoutSize.md" :lg="layoutSize.lg" :xl="layoutSize.xl">
            <el-card>
                <template #header>
                    {{ t('about.label') }}
                </template>
                {{ content }}
                <template #footer>powered by vue {{ version }}</template>
            </el-card>
        </el-col>

        <el-col :xs="layoutSize.xs" :sm="layoutSize.sm" :md="layoutSize.md" :lg="layoutSize.lg" :xl="layoutSize.xl">
            <el-card>
                <template #header>
                    {{ t('about.supportsAudioType') }}
                </template>
                <el-tag v-for="t in supportsAudioType.keys()" :type="supportsAudioType.get(t)">{{ t }}</el-tag>
            </el-card>
        </el-col>

    </el-row>

</template>

<script setup lang="ts">
import { getTauriVersion } from '@tauri-apps/api/app';
import { ref, version } from 'vue';
import { layoutSize } from '@/public';

import { useI18n } from 'vue-i18n';
const { t } = useI18n();

const content = ref('');

getTauriVersion().then(function (tauriVersion) {
    content.value = `powered by tauri ${tauriVersion}`;
}).catch(function (e) {
    content.value = navigator.userAgent;
});


const supportsAudioType = (() => {
    let audio = document.createElement('audio');

    let result = new Map<string, string>();

    let formats = [
        'audio/aac',
        'audio/flac',
        'audio/mpeg',
        'audio/mp4',
        'audio/ogg',
        'audio/wav',
        'audio/webm',
        'audio/x-aiff',
        'audio/x-ape',
    ];

    for (let format of formats) {
        let canPlay: string = audio.canPlayType(format);
        switch (canPlay) {
            case 'probably':
                result.set(format, 'success');
                break;
            case 'maybe':
                result.set(format, 'warning');
                break;
            default:
                result.set(format, 'danger');
                break;
        }
    }
    return result;
})();

</script>