<style scoped>
.el-card {
    margin: auto;
    max-width: 480px;
}
</style>

<template>
    <div v-title="t('setting.label')"></div>

    <el-row :gutter="layoutSize.gutter">
        <el-col :xs="layoutSize.xs" :sm="layoutSize.sm" :md="layoutSize.md" :lg="layoutSize.lg" :xl="layoutSize.xl">
            <el-card>
                <el-form :model="setting" label-width="auto" label-position="top">
                    <el-form-item :label="t('setting.language')">
                        <el-select v-model="setting.language" @change="languageChange">
                            <template #label>
                                <el-tag type="primary">{{ setting.language }}</el-tag>
                                {{ t(`lang.${setting.language}`) }}
                            </template>

                            <el-option v-for="lang in SUPPORT_LOCALES" :label="t(`lang.${lang}`)" :value="lang">
                                <el-tag type="primary">{{ lang }}</el-tag>
                                <span style="float: right;">{{ t(`lang.${lang}`) }}</span>
                            </el-option>
                        </el-select>
                    </el-form-item>
                    <el-form-item :label="t('setting.ampacheURL')">
                        <el-input v-model="setting.ampacheURL" />
                    </el-form-item>
                    <el-form-item :label="t('setting.ampacheAuthType')">
                        <el-radio-group v-model="setting.ampacheAuthType">
                            <el-radio-button v-for="authType in AmpacheAuthType" :label="authType" :value="authType" />
                        </el-radio-group>
                    </el-form-item>

                    <template v-if="setting.ampacheAuthType == AmpacheAuthType.UserWithPassword">
                        <el-form-item :label="t('setting.ampacheUsername')">
                            <el-input v-model="setting.ampacheUsername" />
                        </el-form-item>
                        <el-form-item :label="t('setting.ampachePassword')">
                            <el-input v-model="setting.ampachePassword" show-password />
                        </el-form-item>
                    </template>

                    <template v-if="setting.ampacheAuthType == AmpacheAuthType.UserWithApiKey">
                        <el-form-item :label="t('setting.ampacheUsername')">
                            <el-input v-model="setting.ampacheUsername" />
                        </el-form-item>
                        <el-form-item :label="t('setting.ampacheApiKey')">
                            <el-input v-model="setting.ampacheApiKey" show-password />
                        </el-form-item>
                    </template>

                    <el-form-item :label="t('setting.randomizer')">
                        <el-switch v-model="setting.randomizer" />
                    </el-form-item>

                    <el-form-item>
                        <el-button type="primary" @click="onSave">{{ t('setting.save') }}</el-button>
                        <el-button @click="onTest">{{ t('setting.test') }}</el-button>
                    </el-form-item>
                </el-form>
            </el-card>
        </el-col>

        <el-col :xs="layoutSize.xs" :sm="layoutSize.sm" :md="layoutSize.md" :lg="layoutSize.lg" :xl="layoutSize.xl">
            <el-card v-loading="songLoading">
                <el-alert type="info" show-icon :description="t('setting.localSongSize', { size: musicList.length })"
                    :closable="false">
                    <template #title>
                        {{ t('setting.serverSongSize', { size: client.info.songs }) }}
                    </template>
                </el-alert>
                <!-- TODO: 美化 -->
                <el-button style="margin-top: 5px;" @click="onLoad">{{ t('setting.getSongFromServer') }}</el-button>
            </el-card>
        </el-col>
    </el-row>

</template>

<script setup lang="ts">
import 'element-plus/theme-chalk/el-notification.css';
import { onError } from '@/components/ErrorMessageBox';
import { inject, ref } from "vue";
import { ElNotification } from 'element-plus';
import { setting, writeSetting } from '@/components/AppSetting';
import ampache from '@/components/ampache/v6';
import { layoutSize, musicList } from '@/public';
import { AmpacheAuthType } from '@/types';

import { SUPPORT_LOCALES, loadLanguage } from '@/i18n';
import { useI18n } from 'vue-i18n';
const { locale, t } = useI18n();

const songLoading = ref(false);

const client = inject<ampache>('client', new ampache());
const reloadSongs = inject<() => Promise<void>>('reloadSongs', async () => { onError('reloadSongs inject null') });

function onSave() {
    // 保存设置
    writeSetting().then(function () {
        ElNotification({
            message: t('setting.savedSuccessfully'),
            type: 'success',
        });

        client.setURL(setting.value.ampacheURL);

        switch (setting.value.ampacheAuthType) {
            case AmpacheAuthType.UserWithPassword:
                client.handshake_password(setting.value.ampacheUsername, setting.value.ampachePassword);
                break;
            case AmpacheAuthType.UserWithApiKey:
                client.handshake_apikey(setting.value.ampacheUsername, setting.value.ampacheApiKey);
                break;
            default:
                onError(new Error(t('unsupportedAuthenticationType')));
                break;
        }


    }).catch(onError);
}

function onTest() {
    let client = new ampache(setting.value.ampacheURL);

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
        client.ping().then(function (data) {
            console.log(data);
            ElNotification({
                title: t('setting.testedSuccessfully'),
                message: `${data.server}(${data.compatible}:${data.version})`,
                type: 'success',
            });
        });
    }).catch(onError);
}


function onLoad() {
    songLoading.value = true;
    reloadSongs().then(function () {
        songLoading.value = false;
    });
}

function languageChange() {
    // locale.value = setting.value.language;
    loadLanguage(setting.value.language);
}

</script>