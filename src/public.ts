import { ref } from 'vue';
import type { Music } from './types';


export const musicList = ref<Music[]>([]);
export const randomMusicIndexList = ref<number[]>([]);

export const layoutSize = {
    'gutter': 20,
    'xs': 24,
    'sm': 24,
    'md': 12,
    'lg': 12,
    'xl': 12,
};