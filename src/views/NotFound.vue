<template>
    <!-- <el-card>
        <el-page-header @back="router.back()">
            <template #content>
                <el-tag type="danger">Not Found</el-tag>
            </template>
        </el-page-header>
    </el-card> -->

    <el-empty :description="'Not Found: ' + route.params.pathMatch" />

</template>

<script setup lang="ts">
import { useRoute, useRouter } from 'vue-router';

const route = useRoute();
const router = useRouter();


</script>