# 数学物理公式与代码块压测样张

本文用于压测公式块、多语言代码围栏、嵌套列表与表格在逐行虚拟列表中的渲染稳定性。主窗口按行展示公式源码，点击「富排版精读」可在独立窗口看到 KaTeX 排版结果。

## 1. 经典力学

拉格朗日量与欧拉–拉格朗日方程：

$$
L(q, \dot q, t) = T - V, \qquad \frac{\mathrm{d}}{\mathrm{d}t}\frac{\partial L}{\partial \dot q_i} - \frac{\partial L}{\partial q_i} = 0
$$

哈密顿正则方程（单行公式块）：

$$ \dot q_i = \frac{\partial H}{\partial p_i}, \quad \dot p_i = -\frac{\partial H}{\partial q_i} $$

## 2. 电磁学：麦克斯韦方程组

$$
\begin{aligned}
\nabla \cdot \mathbf{E} &= \frac{\rho}{\varepsilon_0} \\
\nabla \cdot \mathbf{B} &= 0 \\
\nabla \times \mathbf{E} &= -\frac{\partial \mathbf{B}}{\partial t} \\
\nabla \times \mathbf{B} &= \mu_0 \mathbf{J} + \mu_0 \varepsilon_0 \frac{\partial \mathbf{E}}{\partial t}
\end{aligned}
$$

## 3. 量子力学

含时薛定谔方程：

$$
i\hbar \frac{\partial}{\partial t} \Psi(\mathbf{r}, t) = \left[ -\frac{\hbar^2}{2m} \nabla^2 + V(\mathbf{r}, t) \right] \Psi(\mathbf{r}, t)
$$

> [!WARNING]
> 行内公式如 $E = mc^2$ 在主窗口以源码显示，复杂推导请切换到精读窗查看。

## 4. 数学分析与线性代数

1. 高斯积分：$\int_{-\infty}^{\infty} e^{-x^2}\,\mathrm{d}x = \sqrt{\pi}$
2. 欧拉恒等式：$e^{i\pi} + 1 = 0$
3. 谱分解：
   - 实对称矩阵 $A = Q \Lambda Q^{\top}$
   - 奇异值分解 $M = U \Sigma V^{*}$

$$
\mathcal{L}(\theta) = \mathbb{E}_{(x,y)\sim\mathcal{D}}\left[ -\log p_\theta(y \mid x) \right] + \frac{\lambda}{2} \|\theta\|_2^2
$$

## 5. 代码围栏压测

### 5.1 Rust

```rust
/// 逐行分块：行号即块号
fn classify(line: &str) -> Kind {
    match line.trim() {
        "" => Kind::Blank,
        l if l.starts_with('#') => Kind::Heading,
        _ => Kind::Paragraph,
    }
}
```

### 5.2 Python

```python
import numpy as np

def rk4(f, y, t, h):
    k1 = f(t, y)
    k2 = f(t + h / 2, y + h * k1 / 2)
    k3 = f(t + h / 2, y + h * k2 / 2)
    k4 = f(t + h, y + h * k3)
    return y + h * (k1 + 2 * k2 + 2 * k3 + k4) / 6
```

### 5.3 TypeScript（波浪线围栏）

~~~ts
export const fps = (frames: number, ms: number): number =>
  Math.round((frames * 1000) / ms);
~~~

## 6. 常数速查表

| 常数 | 符号 | 数值 | 单位 |
| :--- | :---: | ---: | :--- |
| 光速 | $c$ | 299 792 458 | m/s |
| 普朗克常数 | $h$ | 6.626 070 15 × 10⁻³⁴ | J·s |
| 玻尔兹曼常数 | $k_B$ | 1.380 649 × 10⁻²³ | J/K |
| 精细结构常数 | $\alpha$ | ≈ 1/137.036 | — |

## 7. 待办

- [x] 公式块边界检测（多行 / 单行）
- [x] 反引号与波浪线围栏
- [ ] 公式源码语法着色
