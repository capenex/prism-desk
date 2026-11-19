//! 不定高 `VirtualList` 行高测量缓存、懒更新前缀和与 O(log N) 二分首行定位索引

/// 维护不定高虚拟列表的测量高度缓存、懒前缀和与视口宽度失效检测
#[derive(Debug, Clone)]
pub struct VariableHeightIndex {
    heights: Vec<f32>,
    measured: Vec<bool>,
    prefix_sums: Vec<f32>,
    dirty_from: usize,
    estimated_height: f32,
    cached_width_tenths: u32,
}

impl Default for VariableHeightIndex {
    fn default() -> Self {
        Self {
            heights: Vec::new(),
            measured: Vec::new(),
            prefix_sums: vec![0.0],
            dirty_from: 0,
            estimated_height: 28.0,
            cached_width_tenths: 0,
        }
    }
}

impl VariableHeightIndex {
    pub fn new(total_items: usize, estimated_height: f32) -> Self {
        let mut idx = Self::default();
        idx.sync_config(total_items, estimated_height, 0.0);
        idx
    }

    /// 同步列表总数、估算行高与当前可用行宽。
    /// 若可用行宽发生变化（按 0.1px 量化），自动失效所有已测量缓存并回退为估算行高，返回 `true`。
    pub fn sync_config(
        &mut self,
        total_items: usize,
        estimated_height: f32,
        avail_width_px: f32,
    ) -> bool {
        let est = estimated_height.max(16.0);
        let width_tenths = (avail_width_px.max(0.0) * 10.0).round() as u32;
        let mut width_invalidated = false;

        if width_tenths > 0 {
            if self.cached_width_tenths != 0 && self.cached_width_tenths != width_tenths {
                self.estimated_height = est;
                self.invalidate_heights();
                width_invalidated = true;
            }
            self.cached_width_tenths = width_tenths;
        }

        if (self.estimated_height - est).abs() > 0.01 {
            self.estimated_height = est;
            for (i, h) in self.heights.iter_mut().enumerate() {
                if !self.measured[i] && (*h - est).abs() > 0.01 {
                    *h = est;
                    self.dirty_from = self.dirty_from.min(i);
                }
            }
        }

        let old_len = self.heights.len();
        if total_items > old_len {
            self.heights.resize(total_items, est);
            self.measured.resize(total_items, false);
            self.prefix_sums.resize(total_items + 1, 0.0);
            self.dirty_from = self.dirty_from.min(old_len);
        } else if total_items < old_len {
            self.heights.truncate(total_items);
            self.measured.truncate(total_items);
            self.prefix_sums.truncate(total_items + 1);
            self.dirty_from = self.dirty_from.min(total_items);
        } else if self.prefix_sums.len() != total_items + 1 {
            self.prefix_sums.resize(total_items + 1, 0.0);
            self.dirty_from = 0;
        }

        width_invalidated
    }

    /// 主动失效所有行的测量高度缓存（数据源切换或外部字号变化时调用）
    pub fn invalidate_heights(&mut self) {
        let est = self.estimated_height;
        self.heights.fill(est);
        self.measured.fill(false);
        self.dirty_from = 0;
    }

    /// 回填某一行经 Taffy 布局测算出的真实逻辑高度；高度发生变化时标记前缀和局部失效并返回 `true`
    pub fn set_measured_height(&mut self, index: usize, height_px: f32) -> bool {
        if index >= self.heights.len() {
            return false;
        }
        let h = height_px.max(1.0);
        self.measured[index] = true;
        if (self.heights[index] - h).abs() > 0.05 {
            self.heights[index] = h;
            self.dirty_from = self.dirty_from.min(index);
            true
        } else {
            false
        }
    }

    pub fn is_measured(&self, index: usize) -> bool {
        self.measured.get(index).copied().unwrap_or(false)
    }

    pub fn height_of(&self, index: usize) -> f32 {
        self.heights
            .get(index)
            .copied()
            .unwrap_or(self.estimated_height)
    }

    pub fn len(&self) -> usize {
        self.heights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    pub fn cached_width_tenths(&self) -> u32 {
        self.cached_width_tenths
    }

    fn ensure_prefix_sums(&mut self) {
        let n = self.heights.len();
        if self.prefix_sums.len() != n + 1 {
            self.prefix_sums.resize(n + 1, 0.0);
            self.dirty_from = 0;
        }
        if self.dirty_from >= n {
            return;
        }
        if self.dirty_from == 0 {
            self.prefix_sums[0] = 0.0;
        }
        let mut acc = self.prefix_sums[self.dirty_from];
        for i in self.dirty_from..n {
            acc += self.heights[i];
            self.prefix_sums[i + 1] = acc;
        }
        self.dirty_from = n;
    }

    /// O(1) 稳态返回全部条目的精确累计总高度
    pub fn total_height_px(&mut self) -> f32 {
        self.ensure_prefix_sums();
        self.prefix_sums.last().copied().unwrap_or(0.0)
    }

    /// O(1) 稳态返回第 `index` 行的顶部逻辑偏移量
    pub fn offset_of(&mut self, index: usize) -> f32 {
        self.ensure_prefix_sums();
        let clamped = index.min(self.heights.len());
        self.prefix_sums.get(clamped).copied().unwrap_or(0.0)
    }

    /// O(log N) 二分定位第一个底部严格大于 `scroll_y` 的可见行索引
    pub fn find_first_visible(&mut self, scroll_y: f32) -> usize {
        self.ensure_prefix_sums();
        if self.heights.is_empty() {
            return 0;
        }
        let target = scroll_y.max(0.0);
        let idx = self.prefix_sums[1..].partition_point(|&bottom| bottom <= target);
        idx.min(self.heights.len())
    }
}

#[cfg(test)]
mod tests {
    use super::VariableHeightIndex;

    #[test]
    fn prefix_sum_and_binary_search_locate_exact_rows() {
        let mut idx = VariableHeightIndex::new(5, 30.0);
        assert_eq!(idx.total_height_px(), 150.0);

        assert!(idx.set_measured_height(1, 70.0));
        assert!(idx.set_measured_height(3, 50.0));
        // heights = [30, 70, 30, 50, 30], prefix = [0, 30, 100, 130, 180, 210]
        assert_eq!(idx.total_height_px(), 210.0);
        assert_eq!(idx.offset_of(0), 0.0);
        assert_eq!(idx.offset_of(1), 30.0);
        assert_eq!(idx.offset_of(2), 100.0);
        assert_eq!(idx.offset_of(4), 180.0);
        assert_eq!(idx.offset_of(5), 210.0);

        assert_eq!(idx.find_first_visible(0.0), 0);
        assert_eq!(idx.find_first_visible(29.9), 0);
        assert_eq!(idx.find_first_visible(30.0), 1);
        assert_eq!(idx.find_first_visible(99.9), 1);
        assert_eq!(idx.find_first_visible(100.0), 2);
        assert_eq!(idx.find_first_visible(130.0), 3);
        assert_eq!(idx.find_first_visible(180.0), 4);
        assert_eq!(idx.find_first_visible(210.0), 5);
    }

    #[test]
    fn width_change_invalidates_measured_heights() {
        let mut idx = VariableHeightIndex::default();
        assert!(!idx.sync_config(4, 32.0, 400.0));
        idx.set_measured_height(0, 96.0);
        idx.set_measured_height(2, 64.0);
        assert!(idx.is_measured(0));
        assert_eq!(idx.total_height_px(), 96.0 + 32.0 + 64.0 + 32.0);

        // 相同宽度不失效
        assert!(!idx.sync_config(4, 32.0, 400.0));
        assert!(idx.is_measured(0));

        // 宽度变化触发自动失效
        assert!(idx.sync_config(4, 32.0, 320.0));
        assert!(!idx.is_measured(0));
        assert!(!idx.is_measured(2));
        assert_eq!(idx.total_height_px(), 128.0);
    }

    #[test]
    fn resize_and_empty_index_never_panic() {
        let mut idx = VariableHeightIndex::default();
        assert_eq!(idx.total_height_px(), 0.0);
        assert_eq!(idx.find_first_visible(10.0), 0);

        idx.sync_config(3, 24.0, 300.0);
        idx.set_measured_height(2, 80.0);
        assert_eq!(idx.total_height_px(), 24.0 + 24.0 + 80.0);

        // 扩容
        idx.sync_config(5, 24.0, 300.0);
        assert_eq!(idx.total_height_px(), 24.0 + 24.0 + 80.0 + 24.0 + 24.0);

        // 缩容
        idx.sync_config(2, 24.0, 300.0);
        assert_eq!(idx.total_height_px(), 48.0);
        assert!(!idx.set_measured_height(5, 40.0));
    }
}
